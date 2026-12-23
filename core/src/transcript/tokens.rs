//! The tokens a conversation used, read from its transcripts: every answer of Claude carries the
//! API's `usage`. Live and cheap: each file is read once, then only what was appended.
//!
//! - One answer spreads over several lines (one per content block) with the same `message.id`
//!   and the same `usage`: it counts once, its last line winning (the most complete).
//! - The subagents' files (`<session>/subagents/*.jsonl`) add to their session's total.
//! - The context is what the latest answer of the main conversation read: input, cache read and
//!   cache write. It drops after a compaction.
//! - Each answer is priced as the API would bill it (`pricing`), with its model, its cache
//!   duration, fast mode and web searches: the « équivalent API » of the conversation.
//! - The answers' times are kept minute by minute ([`ActivityMinute`]): when Claude worked, when
//!   a turn ended, and the tokens of each minute, for the day's timeline (`crate::timeline`).

use crate::codex::rollout::is_rollout;
use crate::codex::tokens::Meter;
use crate::currency;
use crate::pricing::{self, AnswerUsage, Cost};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenCount {
    /// Input sent without the cache.
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// Answers of Claude counted (API calls).
    pub answers: u32,
    pub web_searches: u64,
}

impl TokenCount {
    pub fn total(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    fn add(&mut self, other: &TokenCount) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.answers += other.answers;
        self.web_searches += other.web_searches;
    }

    /// What Claude read for this answer.
    fn context(&self) -> u64 {
        self.input + self.cache_read + self.cache_write
    }
}

/// What one model used in a conversation, and its API price.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelTokens {
    /// `claude-opus-5-5`.
    pub model: String,
    pub used: TokenCount,
    /// `None`: a model whose prices Mirador does not know.
    pub cost: Option<Cost>,
}

/// A conversation's tokens, subagents included.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionTokens {
    pub used: TokenCount,
    /// What the latest answer of the main conversation read; `None` before the first answer.
    pub context: Option<u64>,
    /// Most expensive first.
    pub by_model: Vec<ModelTokens>,
}

/// One line of the « équivalent API » detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostLine {
    /// « Opus 5.5 · cache lu », « Recherches web ».
    pub label: String,
    /// « 1,1 M », « 3 ».
    pub amount: String,
    /// « 0,22 $ »; « tarif inconnu » for a model Mirador cannot price.
    pub cost: String,
}

/// One minute of a conversation's work, read from the answers written in it (subagents
/// included): when Claude wrote, whether the main conversation's turn ended, and the tokens of
/// the answers finished in it (an answer counts in the minute of its last line).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ActivityMinute {
    /// The minute's start, in milliseconds since the epoch (a multiple of 60 000).
    pub minute: i64,
    /// The first and the last line written in it, in milliseconds.
    pub first: i64,
    pub last: i64,
    pub tokens: u64,
    /// What those tokens would cost billed by the API, for the answers that could be priced.
    pub cost: f64,
    /// An answer of a model Mirador cannot price.
    pub unpriced: bool,
    /// The answers finished in it (API calls), subagents' included.
    pub answers: u32,
    /// The main conversation's last line in this minute: when, and whether it ended the turn
    /// (`end_turn`); `None` when only subagents wrote, or the line does not tell.
    pub main_last: Option<i64>,
    pub main_finished: Option<bool>,
}

impl ActivityMinute {
    fn empty(minute: i64) -> Self {
        Self {
            minute,
            first: i64::MAX,
            last: i64::MIN,
            ..Self::default()
        }
    }

    /// A line written at `at`.
    fn line(&mut self, at: i64, main: bool, finished: Option<bool>) {
        self.first = self.first.min(at);
        self.last = self.last.max(at);
        if main && self.main_last.is_none_or(|last| at >= last) {
            self.main_last = Some(at);
            self.main_finished = finished;
        }
    }

    fn tokens(&mut self, answer: &Answer) {
        self.tokens += answer.count.total();
        self.answers += answer.count.answers;
        match &answer.cost {
            Some(cost) => self.cost += cost.total(),
            None => self.unpriced = true,
        }
    }

    /// Another file's same minute (a subagent's).
    fn merge(&mut self, other: &ActivityMinute) {
        self.first = self.first.min(other.first);
        self.last = self.last.max(other.last);
        self.tokens += other.tokens;
        self.cost += other.cost;
        self.unpriced |= other.unpriced;
        self.answers += other.answers;
        if let Some(at) = other.main_last {
            if self.main_last.is_none_or(|last| at >= last) {
                self.main_last = Some(at);
                self.main_finished = other.main_finished;
            }
        }
    }
}

/// The minute a moment falls in.
fn minute_of(at: i64) -> i64 {
    at.div_euclid(60_000) * 60_000
}

impl SessionTokens {
    /// What the priced models would cost billed by the API.
    pub fn cost(&self) -> Cost {
        let mut total = Cost::default();
        for model in &self.by_model {
            if let Some(cost) = &model.cost {
                total.add(cost);
            }
        }
        total
    }

    /// « 18,4 M », for a box of figures.
    pub fn total_short(&self) -> String {
        short_count(self.used.total())
    }

    /// « 142 k ».
    pub fn context_short(&self) -> Option<String> {
        self.context.map(short_count)
    }

    /// Mirador knows the prices of none of the models: a figure would read as « nothing ».
    fn unpriced(&self) -> bool {
        !self.by_model.is_empty() && self.by_model.iter().all(|m| m.cost.is_none())
    }

    /// « ≈ 31,20 $ », « ≈ 31,20 $ + ? » when a model's prices are unknown, « — » when they all
    /// are.
    pub fn cost_short(&self) -> String {
        if self.unpriced() {
            return "—".to_string();
        }
        let total = currency::words(self.cost().total());
        if self.by_model.iter().any(|m| m.cost.is_none()) {
            format!("≈ {total} + ?")
        } else {
            format!("≈ {total}")
        }
    }

    /// The model that cost the most, as people say it: « Opus 5.5 ».
    pub fn main_model(&self) -> Option<String> {
        self.by_model
            .first()
            .map(|m| crate::conversation::model_label(&m.model))
    }

    /// « ≈ 412,30 $ au tarif de l'API ».
    pub fn cost_label(&self) -> String {
        if self.unpriced() {
            return tr!("tarif inconnu").to_string();
        }
        let unknown = self.by_model.iter().any(|m| m.cost.is_none());
        let total = currency::words(self.cost().total());
        if unknown {
            tr!(
                "≈ {0} au tarif de l'API (hors modèles au tarif inconnu)",
                total
            )
        } else {
            tr!("≈ {0} au tarif de l'API", total)
        }
    }

    /// Model by model, kind by kind: what the tokens would cost.
    pub fn cost_lines(&self) -> Vec<CostLine> {
        let mut lines = Vec::new();
        let mut searches = 0;
        let mut search_cost = 0.0;
        for model in &self.by_model {
            let name = crate::conversation::model_label(&model.model);
            let u = &model.used;
            searches += u.web_searches;
            let kinds: [(&str, u64, Option<f64>); 4] = [
                (
                    tr!("cache lu"),
                    u.cache_read,
                    model.cost.map(|c| c.cache_read),
                ),
                (
                    tr!("cache écrit"),
                    u.cache_write,
                    model.cost.map(|c| c.cache_write),
                ),
                (tr!("produits"), u.output, model.cost.map(|c| c.output)),
                (tr!("envoyés"), u.input, model.cost.map(|c| c.input)),
            ];
            for (kind, count, cost) in kinds {
                if count == 0 {
                    continue;
                }
                lines.push(CostLine {
                    label: format!("{name} · {kind}"),
                    amount: short_count(count),
                    cost: cost.map_or_else(|| tr!("tarif inconnu").to_string(), currency::words),
                });
            }
            if let Some(cost) = &model.cost {
                search_cost += cost.web_search;
            }
        }
        if searches > 0 {
            lines.push(CostLine {
                label: tr!("Recherches web").into(),
                amount: searches.to_string(),
                cost: currency::words(search_cost),
            });
        }
        lines
    }

    /// « 1,2 M tokens · contexte 84 k · ≈ 412,30 $ au tarif de l'API ».
    pub fn summary(&self) -> String {
        [
            Some(self.total_label()),
            self.context_label(),
            Some(self.cost_label()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    }

    /// « 1,2 M tokens ».
    pub fn total_label(&self) -> String {
        format!("{} tokens", short_count(self.used.total()))
    }

    /// « contexte 84 k ».
    pub fn context_label(&self) -> Option<String> {
        self.context.map(|c| tr!("contexte {0}", short_count(c)))
    }

    /// « 1,1 M lus en cache · 60 k écrits en cache · 45 k produits · 2 k envoyés · 120 réponses ».
    pub fn detail(&self) -> String {
        let u = &self.used;
        [
            tr!("{0} lus en cache", short_count(u.cache_read)),
            tr!("{0} écrits en cache", short_count(u.cache_write)),
            tr!("{0} produits", short_count(u.output)),
            tr!("{0} envoyés", short_count(u.input)),
            trn!(u.answers, "{0} réponse", "{0} réponses"),
        ]
        .join(" · ")
    }
}

impl SessionTokens {
    /// What the cost shown means.
    pub fn cost_note(&self) -> String {
        if self.unpriced() {
            return tr!(
                "Mirador ne connaît pas les tarifs de ce modèle : il compte ses tokens sans en estimer le coût."
            )
            .to_string();
        }
        cost_note()
    }

    /// The same for a session paid with a key of `provider`: an estimate of the bill.
    pub fn billed_note(&self, provider: &str) -> String {
        if self.unpriced() {
            return self.cost_note();
        }
        let meaning = tr!(
            "Session payée au token : estimation aux tarifs publics d'Anthropic du {0}. Le montant facturé se lit chez {1}.",
            crate::i18n::translate(pricing::PRICES_DATE),
            provider
        );
        match currency::status() {
            Some(status) => format!("{meaning} {status}"),
            None => meaning,
        }
    }
}

/// What the « équivalent API » means.
pub fn cost_note() -> String {
    let meaning = tr!(
        "Ce que ces tokens coûteraient facturés par l'API d'Anthropic, aux tarifs publics du {0}. Un abonnement Claude (Pro, Max, Ultra) ne les facture pas ainsi : il compte en quotas.",
        crate::i18n::translate(pricing::PRICES_DATE)
    );
    match currency::status() {
        Some(status) => format!("{meaning} {status}"),
        None => meaning,
    }
}

/// « 950 », « 84 k », « 1,2 M », « 12 M », « 1,8 Md »: three significant figures at most,
/// French decimal comma. In English "950", "84k", "1.2M", "12M", "1.8B".
pub fn short_count(n: u64) -> String {
    let english = crate::i18n::current() == crate::i18n::Language::En;
    let scaled = |value: f64, unit: &str| {
        let text = if value < 10.0 {
            format!("{value:.1}")
        } else {
            format!("{value:.0}")
        };
        let text = text.strip_suffix(".0").unwrap_or(&text);
        if english {
            format!("{text}{unit}")
        } else {
            format!("{}\u{a0}{unit}", text.replace('.', ","))
        }
    };
    match n {
        0..1_000 => n.to_string(),
        1_000..999_500 => scaled(n as f64 / 1_000.0, "k"),
        999_500..999_500_000 => scaled(n as f64 / 1_000_000.0, "M"),
        _ => scaled(n as f64 / 1_000_000_000.0, if english { "B" } else { "Md" }),
    }
}

/// Only what is needed from a line; everything else is skipped unread.
#[derive(Deserialize, Default)]
#[serde(default)]
struct UsageLine {
    #[serde(rename = "type")]
    kind: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "isSidechain")]
    sidechain: Option<bool>,
    message: Option<UsageMessage>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UsageMessage {
    id: Option<String>,
    model: Option<String>,
    usage: Option<ApiUsage>,
    /// `end_turn` on every line of an answer that ends the turn, `tool_use` when it goes on.
    stop_reason: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiUsage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation: Option<CacheCreation>,
    server_tool_use: Option<ServerToolUse>,
    /// `standard` or `fast`.
    speed: Option<String>,
    /// `global` or `us`.
    inference_geo: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CacheCreation {
    ephemeral_5m_input_tokens: Option<u64>,
    ephemeral_1h_input_tokens: Option<u64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ServerToolUse {
    web_search_requests: Option<u64>,
}

/// One answer read from a line.
struct Answer {
    id: Option<String>,
    model: String,
    count: TokenCount,
    cost: Option<Cost>,
    /// Of the main conversation, not a subagent's.
    main: bool,
    /// When the line was written, in milliseconds.
    at: Option<i64>,
    /// The answer ended the turn (`end_turn`), went on (`tool_use`), or the line does not tell.
    finished: Option<bool>,
}

fn answer_of(line: &[u8]) -> Option<Answer> {
    // Most lines are prompts, tool results and file contents: skipped before parsing.
    if !contains(line, b"\"usage\"") || !contains(line, b"\"assistant\"") {
        return None;
    }
    let parsed: UsageLine = serde_json::from_slice(line).ok()?;
    if parsed.kind.as_deref() != Some("assistant") {
        return None;
    }
    let message = parsed.message?;
    // `<synthetic>`: a line Claude Code writes itself, nothing sent to the API.
    if message.model.as_deref().is_some_and(|m| m.starts_with('<')) {
        return None;
    }
    let usage = message.usage?;
    let cache_write = usage.cache_creation_input_tokens.unwrap_or(0);
    // Without the split, the API's default: the 5-minute cache.
    let (write_5m, write_1h) = match &usage.cache_creation {
        Some(c)
            if c.ephemeral_5m_input_tokens.is_some() || c.ephemeral_1h_input_tokens.is_some() =>
        {
            (
                c.ephemeral_5m_input_tokens.unwrap_or(0),
                c.ephemeral_1h_input_tokens.unwrap_or(0),
            )
        }
        _ => (cache_write, 0),
    };
    let web_searches = usage
        .server_tool_use
        .as_ref()
        .and_then(|s| s.web_search_requests)
        .unwrap_or(0);
    let count = TokenCount {
        input: usage.input_tokens.unwrap_or(0),
        output: usage.output_tokens.unwrap_or(0),
        cache_read: usage.cache_read_input_tokens.unwrap_or(0),
        cache_write,
        answers: 1,
        web_searches,
    };
    let model = message.model.unwrap_or_default();
    let finished = match message.stop_reason.as_deref() {
        Some("end_turn" | "stop_sequence") => Some(true),
        Some(_) => Some(false),
        None => None,
    };
    let cost = pricing::answer_cost(
        &model,
        &AnswerUsage {
            input: count.input,
            output: count.output,
            cache_read: count.cache_read,
            cache_write_5m: write_5m,
            cache_write_1h: write_1h,
            web_searches,
            fast: usage.speed.as_deref() == Some("fast"),
            us_only: usage.inference_geo.as_deref() == Some("us"),
        },
    );
    Some(Answer {
        id: message.id,
        model,
        count,
        cost,
        main: parsed.sidechain != Some(true),
        at: parsed.timestamp.as_deref().and_then(super::parse_timestamp),
        finished,
    })
}

/// What an answer's line counts, everything it read included: for a subagent, the figure Claude
/// Code gives of it. `None` for any other line.
pub(super) fn answer_total(line: &[u8]) -> Option<u64> {
    answer_of(line).map(|answer| answer.count.total())
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// One model's total in a file.
#[derive(Debug, Clone, Default)]
struct ModelTotal {
    used: TokenCount,
    cost: Cost,
    /// Every answer of this model could be priced.
    priced: bool,
}

impl ModelTotal {
    fn add(&mut self, answer: &Answer) {
        if self.used.answers == 0 {
            self.priced = true;
        }
        self.used.add(&answer.count);
        match &answer.cost {
            Some(cost) => self.cost.add(cost),
            None => self.priced = false,
        }
    }
}

/// One file, read up to `offset`.
#[derive(Default)]
struct FileState {
    offset: u64,
    /// By model.
    committed: HashMap<String, ModelTotal>,
    /// The latest answer: its next lines may still come.
    pending: Option<Answer>,
    context: Option<u64>,
    /// Minute by minute, the answers committed (the latest one is added when asked).
    minutes: BTreeMap<i64, ActivityMinute>,
    /// A Codex session's file counts its own way.
    codex: Option<Meter>,
}

impl FileState {
    fn of(path: &Path) -> Self {
        Self {
            codex: is_rollout(path).then(Meter::default),
            ..Self::default()
        }
    }

    /// By model, the latest answer included.
    fn totals(&self) -> HashMap<String, ModelTotal> {
        let mut totals = self.committed.clone();
        if let Some(pending) = &self.pending {
            totals
                .entry(pending.model.clone())
                .or_default()
                .add(pending);
        }
        totals
    }

    /// A line written at `at`, in its minute.
    fn line(&mut self, at: Option<i64>, main: bool, finished: Option<bool>) {
        if let Some(at) = at {
            self.minutes
                .entry(minute_of(at))
                .or_insert_with(|| ActivityMinute::empty(minute_of(at)))
                .line(at, main, finished);
        }
    }

    /// What one line adds. True when it adds something.
    fn take_line(&mut self, line: &[u8]) -> bool {
        let Some(meter) = &mut self.codex else {
            let answer = answer_of(line);
            let read = answer.is_some();
            answer.into_iter().for_each(|answer| self.take(answer));
            return read;
        };
        let Some(step) = meter.step(line) else {
            return false;
        };
        match step.used {
            Some(count) => self.take(Answer {
                id: None,
                model: step.model,
                count,
                cost: None,
                main: true,
                at: step.at,
                finished: Some(step.finished),
            }),
            None => self.line(step.at, true, Some(step.finished)),
        }
        true
    }

    fn take(&mut self, answer: Answer) {
        if answer.main {
            self.context = Some(answer.count.context());
        }
        self.line(answer.at, answer.main, answer.finished);
        match &mut self.pending {
            // Another line of the same answer: the latest wins.
            Some(pending) if answer.id.is_some() && pending.id == answer.id => *pending = answer,
            _ => {
                if let Some(previous) = self.pending.replace(answer) {
                    self.committed
                        .entry(previous.model.clone())
                        .or_default()
                        .add(&previous);
                    if let Some(at) = previous.at {
                        // Its minute exists: its lines were recorded.
                        if let Some(minute) = self.minutes.get_mut(&minute_of(at)) {
                            minute.tokens(&previous);
                        }
                    }
                }
            }
        }
    }

    /// The minutes from `since` on, the latest answer's tokens included.
    fn minutes_since(&self, since: i64) -> BTreeMap<i64, ActivityMinute> {
        let mut minutes: BTreeMap<i64, ActivityMinute> = self
            .minutes
            .range(minute_of(since)..)
            .map(|(key, minute)| (*key, *minute))
            .collect();
        if let Some(pending) = &self.pending {
            if let Some(minute) = pending.at.and_then(|at| minutes.get_mut(&minute_of(at))) {
                minute.tokens(pending);
            }
        }
        minutes
    }

    /// Reads the complete lines appended since the last read. True when something was read.
    fn read(&mut self, path: &Path) -> bool {
        let Ok(size) = std::fs::metadata(path).map(|m| m.len()) else {
            return false;
        };
        if size < self.offset {
            // Rewritten from the start: read again.
            *self = FileState::of(path);
        }
        if size == self.offset {
            return false;
        }
        let Ok(mut file) = File::open(path) else {
            return false;
        };
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return false;
        }
        let mut reader = BufReader::with_capacity(256 * 1024, file);
        let mut line = Vec::new();
        let mut changed = false;
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                // A line still being written: read at the next round.
                Ok(_) if line.last() != Some(&b'\n') => break,
                Ok(read) => {
                    self.offset += read as u64;
                    changed |= self.take_line(&line);
                }
            }
        }
        changed
    }
}

/// The files read so far, by path. Kept by the transcripts' thread only.
#[derive(Default)]
pub struct TokenMeter {
    files: HashMap<PathBuf, FileState>,
}

impl TokenMeter {
    /// Reads what was appended to a session's transcript and its subagents' files. Returns the
    /// session's tokens, and whether they changed.
    pub fn update(&mut self, transcript: &Path) -> (SessionTokens, bool) {
        let mut changed = self
            .files
            .entry(transcript.to_path_buf())
            .or_insert_with(|| FileState::of(transcript))
            .read(transcript);
        for path in subagent_files(transcript) {
            changed |= self.files.entry(path.clone()).or_default().read(&path);
        }
        (self.tokens(transcript), changed)
    }

    fn tokens(&self, transcript: &Path) -> SessionTokens {
        let main = self.files.get(transcript);
        let folder = subagents_folder(transcript);
        let mut models: HashMap<String, ModelTotal> = HashMap::new();
        let files = main.into_iter().chain(
            self.files
                .iter()
                .filter(|(path, _)| folder.as_deref().is_some_and(|f| path.starts_with(f)))
                .map(|(_, file)| file),
        );
        for file in files {
            for (model, total) in file.totals() {
                let entry = models.entry(model).or_default();
                if entry.used.answers == 0 {
                    entry.priced = true;
                }
                entry.used.add(&total.used);
                entry.cost.add(&total.cost);
                entry.priced &= total.priced;
            }
        }
        let mut used = TokenCount::default();
        let mut by_model: Vec<ModelTokens> = models
            .into_iter()
            .map(|(model, total)| {
                used.add(&total.used);
                ModelTokens {
                    model,
                    used: total.used,
                    cost: total.priced.then_some(total.cost),
                }
            })
            .collect();
        by_model.sort_by(|a, b| {
            let cost = |m: &ModelTokens| m.cost.map_or(0.0, |c| c.total());
            cost(b)
                .total_cmp(&cost(a))
                .then_with(|| b.used.total().cmp(&a.used.total()))
        });
        SessionTokens {
            used,
            context: main.and_then(|f| f.context),
            by_model,
        }
    }

    /// A session's minutes of work from `since` (milliseconds) on, its subagents' included,
    /// oldest first, as last read by [`TokenMeter::update`].
    pub fn activity(&self, transcript: &Path, since: i64) -> Vec<ActivityMinute> {
        let folder = subagents_folder(transcript);
        let mut merged: BTreeMap<i64, ActivityMinute> = self
            .files
            .get(transcript)
            .map(|file| file.minutes_since(since))
            .unwrap_or_default();
        let subagents = self
            .files
            .iter()
            .filter(|(path, _)| folder.as_deref().is_some_and(|f| path.starts_with(f)));
        for (_, file) in subagents {
            for (key, minute) in file.minutes_since(since) {
                merged
                    .entry(key)
                    .and_modify(|m| m.merge(&minute))
                    .or_insert(minute);
            }
        }
        merged.into_values().collect()
    }

    /// The transcript was read already (its minutes are at hand for [`TokenMeter::activity`]).
    pub fn knows(&self, transcript: &Path) -> bool {
        self.files.contains_key(transcript)
    }

    /// Forgets the files of the transcripts not in `kept` (older than the sessions shown).
    pub fn retain(&mut self, kept: &[PathBuf]) {
        let folders: Vec<PathBuf> = kept.iter().filter_map(|t| subagents_folder(t)).collect();
        self.files.retain(|path, _| {
            kept.iter().any(|t| t == path) || folders.iter().any(|f| path.starts_with(f))
        });
    }
}

/// `<folder>/<session>.jsonl` → `<folder>/<session>/subagents`.
fn subagents_folder(transcript: &Path) -> Option<PathBuf> {
    let stem = transcript.file_stem()?;
    Some(transcript.with_file_name(stem).join("subagents"))
}

fn subagent_files(transcript: &Path) -> Vec<PathBuf> {
    let Some(folder) = subagents_folder(transcript) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "jsonl"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn answer(id: &str, input: u64, output: u64, read: u64, write: u64, sidechain: bool) -> String {
        json!({
            "type": "assistant",
            "isSidechain": sidechain,
            "message": {"id": id, "model": "claude-opus-5-5", "content": [{"type": "text", "text": "usage"}],
                        "usage": {"input_tokens": input, "output_tokens": output,
                                  "cache_read_input_tokens": read, "cache_creation_input_tokens": write}}
        })
        .to_string()
            + "\n"
    }

    #[test]
    fn counts_each_answer_once_then_reads_only_what_was_appended() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s1.jsonl");
        let mut file = File::create(&path).unwrap();
        let prompt = json!({"type": "user", "message": {"content": "parle de usage"}}).to_string();
        write!(
            file,
            "{prompt}\n{}{}",
            answer("m1", 2, 100, 20_000, 5_000, false),
            answer("m1", 2, 120, 20_000, 5_000, false)
        )
        .unwrap();
        let mut meter = TokenMeter::default();
        let (tokens, changed) = meter.update(&path);
        assert!(changed);
        assert_eq!(tokens.used.answers, 1, "two lines, one answer");
        assert_eq!(tokens.used.output, 120, "the last line wins");
        assert_eq!(tokens.context, Some(25_002));

        // A subagent, then a new answer, and half a line still being written.
        let agents = dir.path().join("s1/subagents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(
            agents.join("agent-a.jsonl"),
            answer("a1", 10, 10, 1_000, 0, true),
        )
        .unwrap();
        write!(
            file,
            "{}{{\"type\":\"assis",
            answer("m2", 3, 50, 25_000, 400, false)
        )
        .unwrap();
        let (tokens, changed) = meter.update(&path);
        assert!(changed);
        assert_eq!(tokens.used.answers, 3);
        assert_eq!(tokens.used.output, 120 + 50 + 10);
        assert_eq!(
            tokens.used.total(),
            (2 + 120 + 20_000 + 5_000) + (3 + 50 + 25_000 + 400) + 1_020
        );
        assert_eq!(
            tokens.context,
            Some(25_403),
            "the subagent's answer is not the context"
        );
        assert!(!meter.update(&path).1, "nothing new: nothing read");

        // Priced as the API would bill it: Opus 5.5, cache writes at the 5-minute price here.
        let expected = ((2 + 3 + 10) as f64 * 4.0
            + (120 + 50 + 10) as f64 * 20.0
            + (20_000 + 25_000 + 1_000) as f64 * 0.20
            + (5_000 + 400) as f64 * 5.0)
            / 1_000_000.0;
        assert!(
            (tokens.cost().total() - expected).abs() < 1e-9,
            "{}",
            tokens.cost().total()
        );
        assert_eq!(tokens.by_model.len(), 1);
        let lines = tokens.cost_lines();
        assert_eq!(lines[0].label, "Opus 5.5 · cache lu");
        assert_eq!(lines[0].amount, "46\u{a0}k");
        assert!(tokens.cost_label().starts_with("≈ "));
    }

    fn timed(id: &str, at: &str, stop: &str, output: u64, sidechain: bool) -> String {
        json!({
            "type": "assistant",
            "isSidechain": sidechain,
            "timestamp": at,
            "message": {"id": id, "model": "claude-opus-5-5", "stop_reason": stop,
                        "content": [{"type": "text", "text": "usage"}],
                        "usage": {"input_tokens": 0, "output_tokens": output}}
        })
        .to_string()
            + "\n"
    }

    #[test]
    fn keeps_the_minutes_of_work() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s1.jsonl");
        // 7 December 2026, 9:00:10 UTC, then two lines of one answer at 9:00:40 and 9:01:05.
        let nine = 1_796_634_000_000_i64;
        std::fs::write(
            &path,
            [
                timed("m1", "2026-12-07T09:00:10Z", "tool_use", 100, false),
                timed("m2", "2026-12-07T09:00:40Z", "end_turn", 10, false),
                timed("m2", "2026-12-07T09:01:05Z", "end_turn", 20, false),
            ]
            .concat(),
        )
        .unwrap();
        let agents = dir.path().join("s1/subagents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(
            agents.join("agent-a.jsonl"),
            timed("a1", "2026-12-07T09:01:30Z", "end_turn", 5, true),
        )
        .unwrap();
        let mut meter = TokenMeter::default();
        meter.update(&path);
        let minutes = meter.activity(&path, nine);
        assert_eq!(minutes.len(), 2);
        let (first, second) = (minutes[0], minutes[1]);
        assert_eq!(first.minute, nine);
        assert_eq!((first.first, first.last), (nine + 10_000, nine + 40_000));
        assert_eq!(
            first.tokens, 100,
            "m2 counts in the minute of its last line"
        );
        assert_eq!(first.main_finished, Some(true));
        assert_eq!(second.minute, nine + 60_000);
        assert_eq!(
            second.tokens,
            20 + 5,
            "the latest answer and the subagent's"
        );
        assert_eq!(
            second.main_last,
            Some(nine + 65_000),
            "a subagent's line is not the main's"
        );
        assert_eq!(second.last, nine + 90_000);
        assert!(second.cost > 0.0 && !second.unpriced);
        assert_eq!((first.answers, second.answers), (1, 2));
        assert!(meter.activity(&path, nine + 120_000).is_empty());
    }

    #[test]
    fn short_counts_and_labels() {
        assert_eq!(short_count(950), "950");
        assert_eq!(short_count(1_000), "1\u{a0}k");
        assert_eq!(short_count(84_312), "84\u{a0}k");
        assert_eq!(short_count(999_499), "999\u{a0}k");
        assert_eq!(short_count(1_234_567), "1,2\u{a0}M");
        assert_eq!(short_count(12_345_678), "12\u{a0}M");
        assert_eq!(short_count(1_775_000_000), "1,8\u{a0}Md");
        let used = TokenCount {
            input: 2_000,
            output: 45_000,
            cache_read: 1_100_000,
            cache_write: 60_000,
            answers: 120,
            web_searches: 0,
        };
        let tokens = SessionTokens {
            used,
            context: Some(84_000),
            by_model: vec![ModelTokens {
                model: "claude-opus-5-5".into(),
                used,
                cost: None,
            }],
        };
        assert_eq!(tokens.total_label(), "1,2\u{a0}M tokens");
        assert_eq!(
            tokens.context_label().as_deref(),
            Some("contexte 84\u{a0}k")
        );
        assert_eq!(
            tokens.detail(),
            "1,1\u{a0}M lus en cache · 60\u{a0}k écrits en cache · 45\u{a0}k produits · 2\u{a0}k envoyés · 120 réponses"
        );
        crate::i18n::with_language(crate::i18n::Language::En, || {
            assert_eq!(short_count(84_312), "84k");
            assert_eq!(short_count(1_234_567), "1.2M");
            assert_eq!(short_count(1_775_000_000), "1.8B");
            assert_eq!(tokens.total_label(), "1.2M tokens");
            assert_eq!(tokens.context_label().as_deref(), Some("context 84k"));
            assert_eq!(
                tokens.detail(),
                "1.1M read from cache · 60k written to cache · 45k output · 2k input · 120 answers"
            );
            // No price known at all: no « $0.00 », which would read as free.
            assert_eq!(tokens.cost_label(), "unknown price");
            assert_eq!(tokens.cost_short(), "—");
            let mut mixed = tokens.clone();
            mixed.by_model.push(ModelTokens {
                model: "claude-haiku-4-5".into(),
                used,
                cost: Some(Cost::default()),
            });
            assert_eq!(
                mixed.cost_label(),
                "≈ $0.00 at API prices (excluding models with unknown prices)"
            );
            assert_eq!(mixed.cost_short(), "≈ $0.00 + ?");
            assert_eq!(mixed.cost_note(), cost_note());
            assert!(cost_note().contains("public prices of December 22, 2026."));
        });
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// The transcripts of this machine's last 7 days, timed:
    /// `cargo test --release -p mirador-core -- --ignored --nocapture live_token_meter`.
    #[test]
    #[ignore]
    fn live_token_meter() {
        let projects = crate::paths::home().join(".claude/projects");
        let week = std::time::SystemTime::now() - std::time::Duration::from_secs(7 * 24 * 3600);
        let mut transcripts = Vec::new();
        for folder in std::fs::read_dir(projects).unwrap().flatten() {
            for file in std::fs::read_dir(folder.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                let path = file.path();
                let recent = file
                    .metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t > week);
                if recent && path.extension().is_some_and(|e| e == "jsonl") {
                    transcripts.push(path);
                }
            }
        }
        let mut meter = TokenMeter::default();
        let start = std::time::Instant::now();
        let mut all: Vec<(u64, Option<u64>, String, Vec<String>)> = transcripts
            .iter()
            .map(|t| {
                let (tokens, _) = meter.update(t);
                let models = tokens.by_model.iter().map(|m| m.model.clone()).collect();
                (
                    tokens.used.total(),
                    tokens.context,
                    tokens.cost_label(),
                    models,
                )
            })
            .collect();
        let first = start.elapsed();
        let start = std::time::Instant::now();
        for t in &transcripts {
            meter.update(t);
        }
        let again = start.elapsed();
        all.sort_by_key(|a| std::cmp::Reverse(a.0));
        println!(
            "{} transcripts, first read {first:?}, next round {again:?}",
            transcripts.len()
        );
        for (total, context, cost, models) in all.iter().take(6) {
            println!(
                "  {} total, context {:?}, {cost}, {models:?}",
                short_count(*total),
                context.map(short_count)
            );
        }
    }
}
