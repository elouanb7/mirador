//! « Réponse proposée » (Réglages › Choix du projet, off by default): when Claude ends its turn
//! with the closing lines « Fait — … », « À valider — … », « Suite — … », the chat shows a short
//! reply in the composer's placeholder; Tab writes it in the field, the user edits it and sends
//! it with ↩ as any other message.
//!
//! The second exception to « Mirador ne fait jamais travailler Claude », asked for by the user:
//! the models only suggest a sentence. They never code, and nothing reaches the session without
//! the user's ↩.
//!
//! - Jev (TypeSafe) first: one Choice over what the closing lines expect from the user
//!   ([`Expectation`]), with calibrated probabilities. « Nothing » likely: no suggestion, and
//!   Claude Haiku is not asked.
//! - Then Claude Haiku writes the reply, grounded in « Suite » and « À valider », in the user's
//!   voice (their last prompts of the session as examples of their tone).
//! - One key only: Jev's answer gives a stock reply (« Vas-y »), or Haiku writes without the
//!   gate. No key: nothing, nothing sent.
//!
//! What leaves the machine, and only then: the closing lines, each cut to
//! [`MAX_LINE_CHARS`] characters, to TypeSafe and Anthropic; the user's last
//! [`STYLE_PROMPTS`] prompts of the session, each cut to [`MAX_PROMPT_CHARS`] characters, to
//! Anthropic. Never the rest of Claude's message, a path or the workspace.
//!
//! Each Claude message is asked once (cached by session and message); any failure gives no
//! suggestion, silently.

use crate::api_keys::{ApiKeys, KeyState, Provider};
use crate::conversation::{ChatMessage, ChatRole};
use crate::http::HttpClient;
use crate::model::SessionState;
use crate::picker::{StepError, haiku, jev};
use crate::transcript::IMAGE_ONLY_PROMPT;
use crate::util::truncate;
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// As Réglages names the setting (translated where shown: [`crate::i18n::translate`]).
pub const SETTING_TITLE: &str = tr_key!("Réponse proposée");
/// Messages read back from the end of the transcript: the closing lines and a few prompts.
pub const MESSAGES_READ: usize = 80;
/// Each closing line sent is cut to this.
pub const MAX_LINE_CHARS: usize = 300;
/// The user's last prompts given to Haiku as examples of their tone…
pub const STYLE_PROMPTS: usize = 3;
/// …each cut to this.
pub const MAX_PROMPT_CHARS: usize = 200;
/// « Nothing expected » at least this likely: no suggestion, Haiku is not asked. Jev's
/// probabilities are calibrated; a missed suggestion costs little (the user types), a useless
/// one costs a Haiku call and a distracting placeholder: an even bar.
pub const NOTHING_MIN_PROBABILITY: f64 = 0.5;
/// Without Haiku, Jev's stock reply is offered only when its expectation is at least this
/// likely. A wrong one is only a placeholder, never sent on its own.
pub const STOCK_MIN_PROBABILITY: f64 = 0.6;
/// Haiku writes one or two sentences: past this, the reply is not offered.
pub const MAX_REPLY_CHARS: usize = 280;
/// Haiku's time: a few seconds, the chat shows nothing meanwhile.
pub const HAIKU_TIMEOUT: Duration = Duration::from_secs(5);
/// One or two sentences in a small JSON object, without thinking.
pub const HAIKU_MAX_TOKENS: u32 = 300;
/// The question's name (never sent to the model, it keys the answer).
const QUESTION: &str = "expected_reply";
/// Results kept (one per Claude message asked).
const CACHE_SIZE: usize = 64;

// MARK: - Closing lines

/// Claude's closing lines, as found at the end of its last message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ClosingLines {
    /// « Fait » : what Claude did.
    pub done: Option<String>,
    /// « À valider » : what Claude asks the user to check.
    pub to_check: Option<String>,
    /// « Suite » : the step Claude proposes next.
    pub next: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Done,
    ToCheck,
    Next,
}

impl Label {
    const ALL: [Label; 3] = [Label::Done, Label::ToCheck, Label::Next];

    /// Lower case, accents kept: « à valider » or « a valider ». French or English (« Done —
    /// To check — Next »), whatever Mirador's language: the lines are Claude's. A longer word
    /// before its own start (« next step » before « next »).
    fn words(self) -> &'static [&'static str] {
        match self {
            Label::Done => &["fait", "done"],
            Label::ToCheck => &[
                "à valider",
                "a valider",
                "to validate",
                "to check",
                "to review",
            ],
            Label::Next => &["suite", "next step", "next"],
        }
    }
}

/// The words of « Fait », « À valider » and « Suite », in that order and in every language
/// Mirador reads: `claude_rules` looks for a rule of the user's own asking for them.
pub(crate) fn closing_label_words() -> [&'static [&'static str]; 3] {
    Label::ALL.map(Label::words)
}

/// The closing lines at the very end of `text` (Markdown): the last non-empty lines that each
/// start with « Fait », « À valider » or « Suite », then `—`, `–`, `-` or `:` (bold, italics and
/// list bullets tolerated), or one line holding all of them. `None` unless at least two of the
/// three are there, « À valider » or « Suite » among them.
pub fn closing_lines(text: &str) -> Option<ClosingLines> {
    let mut found = Found::default();
    let mut labels = 0;
    for line in text.lines().rev() {
        let line = line.trim();
        if line.is_empty() {
            if labels == 0 {
                continue;
            }
            break;
        }
        let segments = segments(line);
        if segments.is_empty() {
            break;
        }
        // A label already found: the block above is another one.
        if segments
            .iter()
            .any(|(label, _)| found.get(*label).is_some())
        {
            break;
        }
        for (label, value) in segments {
            labels += 1;
            *found.get_mut(label) = Some(value);
        }
    }
    let found = ClosingLines {
        done: found.done.flatten(),
        to_check: found.to_check.flatten(),
        next: found.next.flatten(),
    };
    (labels >= 2 && (found.to_check.is_some() || found.next.is_some())).then_some(found)
}

/// While reading: `Some(None)` is a label found with nothing after it.
#[derive(Default)]
struct Found {
    done: Option<Option<String>>,
    to_check: Option<Option<String>>,
    next: Option<Option<String>>,
}

impl Found {
    fn get(&self, label: Label) -> Option<&Option<String>> {
        match label {
            Label::Done => self.done.as_ref(),
            Label::ToCheck => self.to_check.as_ref(),
            Label::Next => self.next.as_ref(),
        }
    }

    fn get_mut(&mut self, label: Label) -> &mut Option<Option<String>> {
        match label {
            Label::Done => &mut self.done,
            Label::ToCheck => &mut self.to_check,
            Label::Next => &mut self.next,
        }
    }
}

/// The labelled parts of a line that starts with a label; empty when it does not. Further
/// labels in the line count only capitalised, after a space or a punctuation mark (« Fait — X.
/// À valider — Y. Suite — Z »), so that « la suite : » in a sentence does not cut it.
fn segments(line: &str) -> Vec<(Label, Option<String>)> {
    let line = strip_bullet(line);
    let Some((first, value_start)) = label_at(line, 0, false) else {
        return Vec::new();
    };
    // (label, where the label starts, where its value starts)
    let mut marks = vec![(first, 0, value_start)];
    let mut from = value_start;
    while let Some(mark) = line[from..]
        .char_indices()
        .map(|(i, _)| from + i)
        .find_map(|i| {
            let before = line[..i].chars().next_back()?;
            if !(is_space(before) || "*_.·|;(".contains(before)) {
                return None;
            }
            label_at(line, i, true).map(|(label, value)| (label, i, value))
        })
    {
        from = mark.2;
        marks.push(mark);
    }
    marks
        .iter()
        .enumerate()
        .map(|(n, &(label, _, value_start))| {
            let end = marks.get(n + 1).map_or(line.len(), |next| next.1);
            (label, clean_value(&line[value_start..end]))
        })
        .collect()
}

/// `- `, `* `, `• `, `> `, `1. ` in front of a line.
fn strip_bullet(line: &str) -> &str {
    let mut rest = line.trim_start();
    for bullet in ["- ", "* ", "• ", "> ", "– "] {
        if let Some(after) = rest.strip_prefix(bullet) {
            rest = after.trim_start();
            break;
        }
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits > 0
        && let Some(after) = rest[digits..].strip_prefix(". ")
    {
        rest = after.trim_start();
    }
    rest
}

/// A label at byte `at` of `line` (after optional `*` and `_`), followed by optional markers
/// and spaces, then a separator (`—`, `–`, `:`, or `-` after a space): the label and where its
/// value starts. `capitalised`: the label's first letter must be upper case.
fn label_at(line: &str, at: usize, capitalised: bool) -> Option<(Label, usize)> {
    let rest = line[at..].trim_start_matches(['*', '_']);
    if capitalised && !rest.chars().next().is_some_and(char::is_uppercase) {
        return None;
    }
    // Only the label's letters: `to_lowercase` keeps their byte lengths (À and à are 2 bytes).
    let head: String = rest.chars().take(12).collect::<String>().to_lowercase();
    let word = Label::ALL
        .iter()
        .flat_map(|label| label.words().iter().map(move |word| (*label, *word)))
        .find(|(_, word)| head.starts_with(word));
    let (label, word) = word?;
    let after = &rest[word.len()..];
    if after.chars().next().is_some_and(char::is_alphanumeric) {
        return None;
    }
    let markers = |text: &str| {
        text.len()
            - text
                .trim_start_matches(|c: char| c == '*' || c == '_' || is_space(c))
                .len()
    };
    let skipped = markers(after);
    let after_markers = &after[skipped..];
    let separator = after_markers.chars().next()?;
    let spaced = after[..skipped].chars().any(is_space);
    if !("—–:".contains(separator) || separator == '-' && spaced) {
        return None;
    }
    let value = after_markers[separator.len_utf8()..].trim_start_matches('-');
    let value = &value[markers(value)..];
    Some((label, line.len() - value.len()))
}

fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{a0}' || c == '\u{202f}'
}

/// A value without the markers left around it; `None` when nothing is left.
fn clean_value(value: &str) -> Option<String> {
    let mut value = value.trim_matches(is_space);
    // Punctuation left before the next label (« X. À valider — … », « X · Suite — … »).
    value = value
        .trim_end_matches(['·', '|', ';'])
        .trim_end_matches(is_space);
    // An unbalanced `*` closing what the line opened.
    if value.matches('*').count() % 2 == 1 {
        value = value.trim_end_matches('*').trim_end_matches(is_space);
    }
    if value.matches('*').count() % 2 == 1 {
        value = value.trim_start_matches('*').trim_start_matches(is_space);
    }
    let value = value.trim_matches(is_space);
    if value.is_empty() || value.chars().all(|c| "—–-*_.".contains(c)) {
        return None;
    }
    Some(truncate(value, MAX_LINE_CHARS))
}

/// Claude's last message with closing lines, when the user has not written since: the
/// message (its id keys the cache) and its lines. Tools Claude ran after it are passed over.
pub fn pending_closing(messages: &[ChatMessage]) -> Option<(&ChatMessage, ClosingLines)> {
    let last = messages
        .iter()
        .rev()
        .find(|m| matches!(m.role, ChatRole::User | ChatRole::Assistant))?;
    if last.role != ChatRole::Assistant {
        return None;
    }
    closing_lines(&last.text).map(|lines| (last, lines))
}

/// The user's last [`STYLE_PROMPTS`] prompts, oldest first, each cut to
/// [`MAX_PROMPT_CHARS`]; commands and image-only prompts left out.
pub fn recent_prompts(messages: &[ChatMessage]) -> Vec<String> {
    let mut prompts: Vec<String> = messages
        .iter()
        .rev()
        .filter(|m| m.role == ChatRole::User)
        .map(|m| m.text.trim())
        .filter(|t| !t.is_empty() && !t.starts_with('/') && *t != IMAGE_ONLY_PROMPT)
        .take(STYLE_PROMPTS)
        .map(|t| {
            truncate(
                &t.split_whitespace().collect::<Vec<_>>().join(" "),
                MAX_PROMPT_CHARS,
            )
        })
        .collect();
    prompts.reverse();
    prompts
}

// MARK: - Jev

/// What the closing lines expect from the user, as Jev is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Expectation {
    /// A go-ahead for the step proposed in « Suite ».
    GoAhead,
    /// A choice between options.
    Choose,
    /// A check by hand, then a confirmation.
    Confirm,
    /// Something only the user knows (an answer, a value, an access).
    Inform,
    /// Nothing: the work is done.
    Nothing,
}

impl Expectation {
    pub const ALL: [Expectation; 5] = [
        Expectation::GoAhead,
        Expectation::Choose,
        Expectation::Confirm,
        Expectation::Inform,
        Expectation::Nothing,
    ];

    /// The option's name, which Jev reads.
    pub fn id(self) -> &'static str {
        match self {
            Expectation::GoAhead => "go_ahead",
            Expectation::Choose => "choose",
            Expectation::Confirm => "confirm",
            Expectation::Inform => "inform",
            Expectation::Nothing => "nothing",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.id() == id)
    }

    /// The option's description, which Jev reads.
    fn criterion(self) -> &'static str {
        match self {
            Expectation::GoAhead => {
                "A go-ahead: `closing.next` proposes a concrete next step that the assistant will do itself once the user agrees."
            }
            Expectation::Choose => {
                "A choice: the note offers two or more options or directions, and the user must pick one."
            }
            Expectation::Confirm => {
                "A confirmation: `closing.to_check` asks the user to test, look at or validate something by hand before going on."
            }
            Expectation::Inform => {
                "Information only the user has: an answer to a question, a decision of their own, a value, an access or a file."
            }
            Expectation::Nothing => {
                "Nothing: the work is finished, `closing.next` is missing or says there is nothing left to do, and no reply is expected."
            }
        }
    }

    /// For Haiku's prompt: what Jev read in the lines.
    fn hint(self) -> &'static str {
        match self {
            Expectation::GoAhead => "a go-ahead for the step proposed in “Next”",
            Expectation::Choose => "a choice between the options proposed",
            Expectation::Confirm => "a confirmation after checking “To check”",
            Expectation::Inform => "information only the user has",
            Expectation::Nothing => "nothing",
        }
    }

    /// Without Haiku: a short reply in the user's voice, when one fits whatever the lines say. In
    /// Mirador's language (the conversation's cannot be known without a model).
    pub fn stock_reply(self) -> Option<&'static str> {
        match self {
            Expectation::GoAhead => Some(tr!("Vas-y")),
            Expectation::Confirm => Some(tr!("C'est validé, vas-y pour la suite")),
            Expectation::Choose | Expectation::Inform | Expectation::Nothing => None,
        }
    }
}

/// The question to Jev: what does the closing note expect from the user?
pub const JEV_INSTRUCTIONS: &str = "A coding assistant ended its turn with the closing note in `closing`, in any language: \
`closing.done` is what it did, `closing.to_check` what it asks the user to check, `closing.next` the step it proposes next. \
What does the note expect from the user before the work can go on?";

/// Jev's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// The most likely expectation.
    pub expectation: Expectation,
    /// Its probability.
    pub probability: f64,
    /// The probability of [`Expectation::Nothing`].
    pub nothing: f64,
}

/// The lines as Jev and Haiku get them: only those Claude wrote.
fn closing_state(lines: &ClosingLines) -> Value {
    let mut state = Map::new();
    for (name, value) in [
        ("done", &lines.done),
        ("to_check", &lines.to_check),
        ("next", &lines.next),
    ] {
        if let Some(value) = value {
            state.insert(name.into(), json!(value));
        }
    }
    Value::Object(state)
}

/// The System One request: the closing lines as state, one Choice question.
pub fn jev_request(lines: &ClosingLines) -> Value {
    let criteria: Map<String, Value> = Expectation::ALL
        .iter()
        .map(|e| (e.id().to_string(), json!(e.criterion())))
        .collect();
    json!({
        "model": jev::MODEL,
        "state": {"closing": closing_state(lines)},
        "questions": {
            QUESTION: {
                "type": "choice",
                "instructions": JEV_INSTRUCTIONS,
                "criteria": criteria,
            },
        },
    })
}

/// Reads Jev's Choice answer.
pub fn parse_jev_reply(reply: &Value) -> Result<Verdict, StepError> {
    let answer = reply
        .get("answers")
        .and_then(|a| a.get(QUESTION))
        .ok_or(StepError::Unreadable)?;
    let probabilities = answer
        .get("probabilities")
        .and_then(Value::as_object)
        .ok_or(StepError::Unreadable)?;
    let probability = |e: Expectation| {
        probabilities
            .get(e.id())
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    };
    let expectation = answer
        .get("choice")
        .and_then(Value::as_str)
        .and_then(Expectation::from_id)
        .ok_or(StepError::Unreadable)?;
    Ok(Verdict {
        expectation,
        probability: probability(expectation),
        nothing: probability(Expectation::Nothing),
    })
}

// MARK: - Haiku

/// Haiku's instructions, in English: the reply itself is in the developer's language, read from
/// their last messages (or Claude's lines when there are none).
pub const HAIKU_SYSTEM: &str = "You write the reply a developer would send to Claude Code, their coding assistant, \
which just ended its turn with three lines: “Done” (what Claude did), “To check” (what it asks the developer to verify) \
and “Next” (the step it proposes). In the developer's place, write a short sentence, two at most, \
in the first person and in their tone (casual, no greeting or polite formula; the informal “you” in languages that have one), \
to start or steer what comes next. Write in the developer's language: the language of their last messages, \
or else the language of Claude's lines. Rely only on “Next” and “To check”: invent no test result, \
no figure, no information only the developer has. If Claude offers several options and recommends one, \
take that one. If the reply needs information only the developer has, or if nothing is expected, \
leave the reply empty.";

/// The user's message to Haiku: the lines, what Jev read in them, the user's last prompts.
pub fn haiku_prompt(
    lines: &ClosingLines,
    expectation: Option<Expectation>,
    prompts: &[String],
) -> String {
    let mut prompt = String::from("End of Claude's message:\n");
    for (label, value) in [
        ("Done", &lines.done),
        ("To check", &lines.to_check),
        ("Next", &lines.next),
    ] {
        if let Some(value) = value {
            prompt.push_str(&format!("{label} — {value}\n"));
        }
    }
    if let Some(expectation) = expectation {
        prompt.push_str(&format!(
            "\nWhat Claude expects, from a first sort: {}.\n",
            expectation.hint()
        ));
    }
    if !prompts.is_empty() {
        prompt.push_str(
            "\nThe developer's last messages in this conversation (for the tone and the language):\n",
        );
        for p in prompts {
            prompt.push_str(&format!("- “{p}”\n"));
        }
    }
    prompt.trim_end().to_string()
}

/// The Messages API body: the answer constrained to `{reply}`, no thinking, low effort (a
/// sentence; Haiku 5.5 takes thinking off at this effort).
pub fn haiku_request(
    lines: &ClosingLines,
    expectation: Option<Expectation>,
    prompts: &[String],
) -> Value {
    json!({
        "model": haiku::MODEL,
        "max_tokens": HAIKU_MAX_TOKENS,
        "system": HAIKU_SYSTEM,
        "messages": [{"role": "user", "content": haiku_prompt(lines, expectation, prompts)}],
        "thinking": {"type": "disabled"},
        "output_config": {
            "effort": "low",
            "format": {
                "type": "json_schema",
                "schema": {
                    "type": "object",
                    "properties": {"reply": {"type": "string"}},
                    "required": ["reply"],
                    "additionalProperties": false,
                },
            },
        },
    })
}

/// Haiku's reply, on one line, without quotes around it; `None` when it left it empty or wrote
/// more than a short reply.
pub fn parse_haiku_reply(reply: &Value) -> Result<Option<String>, StepError> {
    let answer = haiku::json_answer(reply)?;
    let text = answer
        .get("reply")
        .and_then(Value::as_str)
        .ok_or(StepError::Unreadable)?;
    Ok(clean_reply(text))
}

fn clean_reply(text: &str) -> Option<String> {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let unquoted = joined
        .trim_start_matches(['«', '"', '“'])
        .trim_end_matches(['»', '"', '”'])
        .trim();
    (!unquoted.is_empty() && unquoted.chars().count() <= MAX_REPLY_CHARS)
        .then(|| unquoted.to_string())
}

// MARK: - Pipeline

/// What the models are given.
#[derive(Debug, Clone, Copy)]
pub struct SuggestInput<'a> {
    pub lines: &'a ClosingLines,
    pub prompts: &'a [String],
}

/// Jev (with `typesafe`), then Haiku (with `anthropic`); see the module's comment. Blocks on
/// the network (2 s for Jev, 5 s for Haiku at most): never on the interface's thread.
pub fn suggest(
    http: &dyn HttpClient,
    typesafe: Option<&str>,
    anthropic: Option<&str>,
    input: SuggestInput,
) -> Option<String> {
    let verdict = typesafe.and_then(|key| {
        jev::post(http, key, jev_request(input.lines))
            .and_then(|reply| parse_jev_reply(&reply))
            .map_err(|error| eprintln!("mirador: reply suggestion: jev: {error:?}"))
            .ok()
    });
    if verdict
        .as_ref()
        .is_some_and(|v| v.nothing >= NOTHING_MIN_PROBABILITY)
    {
        return None;
    }
    match anthropic {
        Some(key) => {
            let expectation = verdict.as_ref().map(|v| v.expectation);
            let body = haiku_request(input.lines, expectation, input.prompts);
            haiku::post_api(http, key, body, HAIKU_TIMEOUT)
                .and_then(|reply| parse_haiku_reply(&reply))
                .map_err(|error| eprintln!("mirador: reply suggestion: haiku: {error:?}"))
                .ok()
                .flatten()
        }
        None => verdict
            .filter(|v| v.probability >= STOCK_MIN_PROBABILITY)
            .and_then(|v| v.expectation.stock_reply())
            .map(str::to_string),
    }
}

/// « Réglages › Choix du projet › Réponse proposée » : what is sent where, with the keys saved.
pub fn setting_detail(typesafe: KeyState, anthropic: KeyState) -> String {
    let lines = tr!("les lignes « Fait », « À valider » et « Suite » de Claude");
    let prompts = tr!(
        "les {0} derniers messages envoyés à Claude dans la session (coupés à {1} caractères)",
        STYLE_PROMPTS,
        MAX_PROMPT_CHARS
    );
    // The Mac has « Outils d'IA »; Windows and Linux keep the rules in Intégrations until their
    // interface gets the tab.
    let gist = if cfg!(target_os = "macos") {
        tr!(
            "À la fin d'un tour de Claude, une réponse courte en italique dans le champ ; Tab l'écrit, rien ne part sans ↩. Il faut que Claude finisse par « Fait — À valider — Suite » : « Lignes de fin des réponses » dans Réglages › Outils d’IA."
        )
    } else {
        tr!(
            "À la fin d'un tour de Claude, une réponse courte en italique dans le champ ; Tab l'écrit, rien ne part sans ↩. Il faut que Claude finisse par « Fait — À valider — Suite » : « Lignes de fin des réponses » dans Réglages › Intégrations."
        )
    };
    let sent = match (typesafe, anthropic) {
        (KeyState::Present, KeyState::Present) => tr!(
            "Partent : {0} chez TypeSafe (Jev, qui juge si une réponse est attendue), puis ces lignes et {1} chez Anthropic (Claude Haiku, qui l'écrit).",
            lines,
            prompts
        ),
        (KeyState::Present, _) => tr!(
            "Partent : {0} chez TypeSafe (Jev) ; sans clé Anthropic, la réponse est une formule courte (« Vas-y »).",
            lines
        ),
        (_, KeyState::Present) => {
            tr!(
                "Partent : {0} et {1} chez Anthropic (Claude Haiku).",
                lines,
                prompts
            )
        }
        (KeyState::Unknown, _) | (_, KeyState::Unknown) => tr!("Lecture du trousseau…").to_string(),
        _ => tr!(
            "Clé TypeSafe ou Anthropic à enregistrer dans Clés API. Sans clé, rien n'est envoyé."
        )
        .to_string(),
    };
    format!("{gist} {sent}")
}

// MARK: - Service

/// Which suggestion: a Claude message of a session, and the keys that were there.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CacheKey {
    session_id: String,
    message_id: String,
    lines: ClosingLines,
    typesafe: bool,
    anthropic: bool,
    /// Mirador's: the replies written without Haiku (« Vas-y ») are in it.
    language: crate::i18n::Language,
}

type Slot = Arc<OnceLock<Option<String>>>;

/// The pipeline with its memory: each Claude message is asked once, even when the chat asks
/// twice at the same time (the second call waits for the first one's answer).
pub struct ReplySuggester {
    http: Arc<dyn HttpClient>,
    keys: Arc<ApiKeys>,
    cache: Mutex<VecDeque<(CacheKey, Slot)>>,
}

impl ReplySuggester {
    pub fn new(http: Arc<dyn HttpClient>, keys: Arc<ApiKeys>) -> Self {
        Self {
            http,
            keys,
            cache: Mutex::new(VecDeque::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<(CacheKey, Slot)>> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The reply to offer for a session (`state`: its state now; `messages`: its last
    /// messages, oldest first). `None` while Claude works or waits for an answer, when the
    /// user wrote after Claude's last message, when that message has no closing lines, or
    /// without a key. Blocks on the keychain and the network: never on the interface's thread.
    pub fn suggestion(
        &self,
        session_id: &str,
        state: SessionState,
        messages: &[ChatMessage],
    ) -> Option<String> {
        if !matches!(state, SessionState::Review | SessionState::Idle) {
            return None;
        }
        let (message, lines) = pending_closing(messages)?;
        let typesafe = self.keys.key(Provider::TypeSafe).ok().flatten();
        let anthropic = self.keys.key(Provider::Anthropic).ok().flatten();
        if typesafe.is_none() && anthropic.is_none() {
            return None;
        }
        let key = CacheKey {
            session_id: session_id.to_string(),
            message_id: message.id.clone(),
            lines,
            typesafe: typesafe.is_some(),
            anthropic: anthropic.is_some(),
            language: crate::i18n::current(),
        };
        let slot = {
            let mut cache = self.lock();
            match cache.iter().find(|(k, _)| *k == key) {
                Some((_, slot)) => slot.clone(),
                None => {
                    if cache.len() >= CACHE_SIZE {
                        cache.pop_front();
                    }
                    let slot = Slot::default();
                    cache.push_back((key.clone(), slot.clone()));
                    slot
                }
            }
        };
        slot.get_or_init(|| {
            let prompts = recent_prompts(messages);
            let input = SuggestInput {
                lines: &key.lines,
                prompts: &prompts,
            };
            suggest(
                self.http.as_ref(),
                typesafe.as_deref(),
                anthropic.as_deref(),
                input,
            )
        })
        .clone()
    }

    /// « Réponse proposée » in Réglages: what is sent where; and whether a key is saved.
    pub fn setting(&self) -> (String, bool) {
        let typesafe = self.keys.state(Provider::TypeSafe);
        let anthropic = self.keys.state(Provider::Anthropic);
        (
            setting_detail(typesafe, anthropic),
            typesafe == KeyState::Present || anthropic == KeyState::Present,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::HttpError;
    use crate::http::testing::FakeHttp;
    use crate::secrets::{MemorySecret, SecretStore};

    fn lines(done: Option<&str>, to_check: Option<&str>, next: Option<&str>) -> ClosingLines {
        ClosingLines {
            done: done.map(str::to_string),
            to_check: to_check.map(str::to_string),
            next: next.map(str::to_string),
        }
    }

    #[test]
    fn reads_the_usual_closing_lines() {
        let text = "J'ai corrigé l'export.\n\nDétails :\n- a\n- b\n\nFait — Export CSV corrigé.\nÀ valider — Ouvrir un export dans Excel.\nSuite — Ajouter l'export PDF.\n";
        assert_eq!(
            closing_lines(text),
            Some(lines(
                Some("Export CSV corrigé."),
                Some("Ouvrir un export dans Excel."),
                Some("Ajouter l'export PDF.")
            ))
        );
    }

    #[test]
    fn reads_the_closing_lines_in_english() {
        let expected = Some(lines(Some("A"), Some("B"), Some("C")));
        for text in [
            "Fixed it.\n\nDone — A\nTo check — B\nNext — C",
            "**Done:** A\n**To validate:** B\n**Next step:** C",
            "Done — A · To review — B · Next — C",
        ] {
            assert_eq!(closing_lines(text), expected, "{text}");
        }
        // A sentence that only starts like a label is not one.
        assert_eq!(closing_lines("Nextly — A\nDone — B"), None);
    }

    #[test]
    fn tolerates_separators_bold_and_bullets() {
        let variants = [
            "**Fait** — A\n**À valider** — B\n**Suite** — C",
            "**Fait —** A\n**À valider —** B\n**Suite —** C",
            "Fait : A\nÀ valider : B\nSuite : C",
            "Fait\u{a0}: A\nA valider - B\nSuite – C",
            "- **Fait** : A\n- **À valider** : B\n- **Suite** : C",
            "*Fait — A*\n*À valider — B*\n*Suite — C*",
            "Fait — A · À valider — B · Suite — C",
            "Fait — A. À valider — B. Suite — C",
            "**Fait** — A **À valider** — B **Suite** — C",
        ];
        for text in variants {
            let found = closing_lines(text).unwrap_or_else(|| panic!("{text:?}"));
            assert_eq!(
                found.done.as_deref().map(|d| d.trim_end_matches('.')),
                Some("A"),
                "{text:?}"
            );
            assert_eq!(
                found.to_check.as_deref().map(|d| d.trim_end_matches('.')),
                Some("B"),
                "{text:?}"
            );
            assert_eq!(found.next.as_deref(), Some("C"), "{text:?}");
        }
    }

    #[test]
    fn two_labels_are_enough_and_one_is_not() {
        assert_eq!(
            closing_lines("Fait — A\nSuite — B"),
            Some(lines(Some("A"), None, Some("B")))
        );
        assert_eq!(
            closing_lines("À valider — rien\nSuite — B"),
            Some(lines(None, Some("rien"), Some("B")))
        );
        assert_eq!(closing_lines("Suite — B"), None, "a lone line may be prose");
        assert_eq!(
            closing_lines("Fait — A\nÀ valider —\nSuite — "),
            None,
            "nothing to reply to"
        );
    }

    #[test]
    fn the_block_must_end_the_message() {
        assert_eq!(
            closing_lines("Fait — A\nÀ valider — B\nSuite — C\n\nUne dernière remarque."),
            None
        );
        assert_eq!(closing_lines("Rien de spécial ici.\nTout va bien."), None);
        assert_eq!(
            closing_lines("Pour la suite : on verra.\nLa suite — demain."),
            None,
            "lower case « la suite » is not a label"
        );
        let two_blocks = "Fait — vieux\nSuite — vieux\n\nFait — A\nÀ valider — B\nSuite — C";
        assert_eq!(
            closing_lines(two_blocks),
            Some(lines(Some("A"), Some("B"), Some("C")))
        );
        assert_eq!(
            closing_lines("Faites — A\nSuites — B"),
            None,
            "a longer word is not a label"
        );
        assert_eq!(
            closing_lines("Fait-il beau ?\nSuite-moi"),
            None,
            "a hyphen needs a space before it"
        );
        assert_eq!(
            closing_lines("1. **Fait** — A\n2. **Suite** — B"),
            Some(lines(Some("A"), None, Some("B")))
        );
    }

    #[test]
    fn a_mid_line_lower_case_suite_does_not_cut() {
        let found = closing_lines("Fait — préparé la suite : les tests\nSuite — C").unwrap();
        assert_eq!(found.done.as_deref(), Some("préparé la suite : les tests"));
    }

    #[test]
    fn long_lines_are_cut() {
        let long = "x".repeat(500);
        let found = closing_lines(&format!("Fait — {long}\nSuite — C")).unwrap();
        assert_eq!(found.done.unwrap().chars().count(), MAX_LINE_CHARS);
    }

    fn message(id: &str, role: ChatRole, text: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            role,
            text: text.into(),
            detail: None,
            at: 0,
            tool_use_id: None,
            output: None,
            output_error: false,
            diff: Vec::new(),
            added: 0,
            removed: 0,
            tool_name: None,
            tool_target: None,
            tool_description: None,
            tool_meta: None,
            images: Vec::new(),
        }
    }

    const CLOSING: &str = "Corrigé.\n\nFait — Export corrigé.\nÀ valider — Ouvrir un export.\nSuite — Ajouter le PDF.";

    #[test]
    fn only_when_the_user_has_not_written_since() {
        let mut messages = vec![
            message("u1", ChatRole::User, "Corrige l'export stp"),
            message("a1", ChatRole::Assistant, CLOSING),
            message("t1", ChatRole::Tool, "Bash · git status"),
        ];
        let (last, found) = pending_closing(&messages).unwrap();
        assert_eq!(last.id, "a1");
        assert_eq!(found.next.as_deref(), Some("Ajouter le PDF."));
        messages.push(message("u2", ChatRole::User, "vas-y"));
        assert!(pending_closing(&messages).is_none());
        messages.push(message("a2", ChatRole::Assistant, "Je m'y mets."));
        assert!(pending_closing(&messages).is_none(), "no closing lines");
    }

    #[test]
    fn the_style_examples_are_the_last_prompts() {
        let messages = vec![
            message("u0", ChatRole::User, "tout premier"),
            message("u1", ChatRole::User, "ok   go\npour la suite"),
            message("a1", ChatRole::Assistant, "…"),
            message("u2", ChatRole::User, "/compact"),
            message("u3", ChatRole::User, IMAGE_ONLY_PROMPT),
            message("u4", ChatRole::User, &"y".repeat(400)),
            message("u5", ChatRole::User, "vas-y"),
        ];
        let prompts = recent_prompts(&messages);
        assert_eq!(prompts.len(), 3);
        assert_eq!(prompts[0], "ok go pour la suite");
        assert_eq!(prompts[1].chars().count(), MAX_PROMPT_CHARS);
        assert_eq!(prompts[2], "vas-y");
    }

    // MARK: Models

    fn jev_reply(choice: &str, probabilities: &[(&str, f64)]) -> Value {
        let p: Map<String, Value> = probabilities
            .iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect();
        json!({
            "model": "jev-1.14.0",
            "answers": {"expected_reply": {"type": "choice", "choice": choice, "confidence": 0.6, "probabilities": p}},
            "usage": {"input_tokens": 300, "output_tokens": 10},
        })
    }

    fn haiku_reply(text: &str) -> Value {
        json!({
            "id": "msg_01",
            "type": "message",
            "role": "assistant",
            "model": "claude-haiku-5-5",
            "content": [{"type": "text", "text": json!({"reply": text}).to_string()}],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 400, "output_tokens": 20},
        })
    }

    fn sample() -> ClosingLines {
        lines(
            Some("Export corrigé."),
            Some("Ouvrir un export."),
            Some("Ajouter le PDF."),
        )
    }

    #[test]
    fn the_jev_request_holds_only_the_closing_lines() {
        let body = jev_request(&lines(Some("A"), None, Some("C")));
        assert_eq!(body["model"], "jev-latest");
        assert_eq!(
            body["state"],
            json!({"closing": {"done": "A", "next": "C"}})
        );
        let question = &body["questions"]["expected_reply"];
        assert_eq!(question["type"], "choice");
        assert!(
            question["instructions"]
                .as_str()
                .unwrap()
                .contains("`closing.next`")
        );
        assert_eq!(
            question["criteria"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            ["go_ahead", "choose", "confirm", "inform", "nothing"]
        );
    }

    #[test]
    fn reads_jevs_verdict() {
        let verdict = parse_jev_reply(&jev_reply(
            "go_ahead",
            &[("go_ahead", 0.7), ("confirm", 0.2), ("nothing", 0.1)],
        ))
        .unwrap();
        assert_eq!(verdict.expectation, Expectation::GoAhead);
        assert_eq!(verdict.probability, 0.7);
        assert_eq!(verdict.nothing, 0.1);
        assert_eq!(
            parse_jev_reply(&jev_reply("maybe", &[("maybe", 1.0)])),
            Err(StepError::Unreadable)
        );
    }

    #[test]
    fn the_haiku_request_gives_the_lines_the_hint_and_the_tone() {
        let prompts = vec!["vas-y".to_string(), "ok go".to_string()];
        let body = haiku_request(&sample(), Some(Expectation::Confirm), &prompts);
        assert_eq!(body["model"], "claude-haiku-5-5");
        assert_eq!(body["system"], HAIKU_SYSTEM);
        assert_eq!(body["thinking"], json!({"type": "disabled"}));
        assert_eq!(body["output_config"]["effort"], "low");
        assert_eq!(
            body["output_config"]["format"]["schema"]["required"],
            json!(["reply"])
        );
        let prompt = body["messages"][0]["content"].as_str().unwrap();
        assert!(prompt.starts_with("End of Claude's message:\nDone — Export corrigé.\nTo check — Ouvrir un export.\nNext — Ajouter le PDF.\n"), "{prompt}");
        assert!(prompt.contains("a confirmation after checking"), "{prompt}");
        assert!(prompt.ends_with("- “vas-y”\n- “ok go”"), "{prompt}");
        for field in ["temperature", "top_p", "top_k"] {
            assert!(body.get(field).is_none());
        }
        let bare = haiku_prompt(&sample(), None, &[]);
        assert!(!bare.contains("first sort") && !bare.contains("last messages"));
    }

    #[test]
    fn reads_haikus_reply() {
        assert_eq!(
            parse_haiku_reply(&haiku_reply("  « Ok, vas-y\npour le PDF. » ")),
            Ok(Some("Ok, vas-y pour le PDF.".into()))
        );
        assert_eq!(parse_haiku_reply(&haiku_reply("")), Ok(None));
        assert_eq!(parse_haiku_reply(&haiku_reply(&"a ".repeat(200))), Ok(None));
        let refused = json!({"type": "message", "content": [], "stop_reason": "refusal"});
        assert_eq!(parse_haiku_reply(&refused), Err(StepError::Declined));
        let cut = json!({"content": [{"type": "text", "text": "{\"reply\": \"Ok va"}], "stop_reason": "max_tokens"});
        assert_eq!(parse_haiku_reply(&cut), Err(StepError::Unreadable));
    }

    fn input<'a>(lines: &'a ClosingLines, prompts: &'a [String]) -> SuggestInput<'a> {
        SuggestInput { lines, prompts }
    }

    #[test]
    fn jev_then_haiku() {
        let http = FakeHttp::default();
        http.reply(
            "/v1/systemone",
            200,
            jev_reply("go_ahead", &[("go_ahead", 0.8), ("nothing", 0.05)]),
        );
        http.reply("/v1/messages", 200, haiku_reply("Ok, vas-y pour le PDF."));
        let lines = sample();
        let reply = suggest(
            &http,
            Some("ts-key"),
            Some("sk-ant-key"),
            input(&lines, &[]),
        );
        assert_eq!(reply.as_deref(), Some("Ok, vas-y pour le PDF."));
        let sent = http.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].header_value("authorization"), Some("Bearer ts-key"));
        assert_eq!(sent[0].timeout, Duration::from_secs(2));
        assert_eq!(sent[1].header_value("x-api-key"), Some("sk-ant-key"));
        assert_eq!(sent[1].timeout, HAIKU_TIMEOUT);
        let prompt = sent[1].body.as_ref().unwrap()["messages"][0]["content"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(prompt.contains("a go-ahead"), "Jev's reading goes to Haiku");
    }

    #[test]
    fn nothing_expected_skips_haiku() {
        let http = FakeHttp::default();
        http.reply(
            "/v1/systemone",
            200,
            jev_reply("nothing", &[("nothing", 0.7), ("go_ahead", 0.3)]),
        );
        let lines = sample();
        assert_eq!(
            suggest(&http, Some("ts"), Some("sk"), input(&lines, &[])),
            None
        );
        assert_eq!(http.sent().len(), 1, "Haiku is not asked");
    }

    #[test]
    fn jev_alone_gives_a_stock_reply() {
        let http = FakeHttp::default();
        let lines = sample();
        http.reply(
            "/v1/systemone",
            200,
            jev_reply("go_ahead", &[("go_ahead", 0.75), ("nothing", 0.1)]),
        );
        assert_eq!(
            suggest(&http, Some("ts"), None, input(&lines, &[])).as_deref(),
            Some("Vas-y")
        );
        http.reply(
            "/v1/systemone",
            200,
            jev_reply("go_ahead", &[("go_ahead", 0.45), ("confirm", 0.4)]),
        );
        assert_eq!(
            suggest(&http, Some("ts"), None, input(&lines, &[])),
            None,
            "not sure enough"
        );
        http.reply(
            "/v1/systemone",
            200,
            jev_reply("choose", &[("choose", 0.9)]),
        );
        assert_eq!(
            suggest(&http, Some("ts"), None, input(&lines, &[])),
            None,
            "a choice is the user's"
        );
        assert!(http.sent().iter().all(|r| r.url.contains("typesafe")));
    }

    #[test]
    fn haiku_alone_skips_the_gate() {
        let http = FakeHttp::default();
        http.reply("/v1/messages", 200, haiku_reply("Go pour le PDF."));
        let lines = sample();
        let prompts = vec!["vas-y".to_string()];
        assert_eq!(
            suggest(&http, None, Some("sk"), input(&lines, &prompts)).as_deref(),
            Some("Go pour le PDF.")
        );
        let sent = http.sent();
        assert_eq!(sent.len(), 1);
        let prompt = sent[0].body.as_ref().unwrap()["messages"][0]["content"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(!prompt.contains("first sort"));
    }

    #[test]
    fn a_failed_jev_leaves_haiku_and_errors_give_nothing() {
        let http = FakeHttp::default();
        let lines = sample();
        http.fail("/v1/systemone", HttpError::Timeout);
        http.reply("/v1/messages", 200, haiku_reply("Vas-y."));
        assert_eq!(
            suggest(&http, Some("ts"), Some("sk"), input(&lines, &[])).as_deref(),
            Some("Vas-y.")
        );
        http.reply(
            "/v1/systemone",
            200,
            jev_reply("go_ahead", &[("go_ahead", 0.9)]),
        );
        http.reply("/v1/messages", 529, json!({"type": "error"}));
        assert_eq!(
            suggest(&http, Some("ts"), Some("sk"), input(&lines, &[])),
            None
        );
        http.reply("/v1/systemone", 401, json!({"detail": "Invalid API key"}));
        assert_eq!(suggest(&http, Some("ts"), None, input(&lines, &[])), None);
        assert_eq!(suggest(&http, None, None, input(&lines, &[])), None);
    }

    // MARK: Service

    fn keys(http: Arc<FakeHttp>, typesafe: bool, anthropic: bool) -> Arc<ApiKeys> {
        let store = |key: Option<&str>| -> Arc<dyn SecretStore> {
            Arc::new(match key {
                Some(key) => MemorySecret::with(key),
                None => MemorySecret::default(),
            })
        };
        Arc::new(ApiKeys::new(
            http,
            vec![
                (Provider::TypeSafe, store(typesafe.then_some("ts-key"))),
                (
                    Provider::Anthropic,
                    store(anthropic.then_some("sk-ant-key")),
                ),
            ],
        ))
    }

    fn conversation() -> Vec<ChatMessage> {
        vec![
            message("u1", ChatRole::User, "corrige l'export"),
            message("a1", ChatRole::Assistant, CLOSING),
        ]
    }

    #[test]
    fn each_message_is_asked_once() {
        let http = Arc::new(FakeHttp::default());
        http.reply("/v1/messages", 200, haiku_reply("Vas-y pour le PDF."));
        let suggester = ReplySuggester::new(http.clone(), keys(http.clone(), false, true));
        let messages = conversation();
        for _ in 0..3 {
            assert_eq!(
                suggester
                    .suggestion("s1", SessionState::Review, &messages)
                    .as_deref(),
                Some("Vas-y pour le PDF.")
            );
        }
        assert_eq!(http.sent().len(), 1);

        // A failure is remembered too: no new call for the same message.
        http.fail("/v1/messages", HttpError::Timeout);
        assert_eq!(
            suggester.suggestion("s2", SessionState::Idle, &messages),
            None
        );
        assert_eq!(
            suggester.suggestion("s2", SessionState::Idle, &messages),
            None
        );
        assert_eq!(http.sent().len(), 2);

        // A new message of Claude's is asked.
        let mut next = messages.clone();
        next.push(message("u2", ChatRole::User, "ok"));
        next.push(message(
            "a2",
            ChatRole::Assistant,
            "Fait — PDF.\nSuite — rien.",
        ));
        http.reply("/v1/messages", 200, haiku_reply(""));
        assert_eq!(
            suggester.suggestion("s1", SessionState::Review, &next),
            None
        );
        assert_eq!(http.sent().len(), 3);
    }

    #[test]
    fn nothing_is_asked_while_claude_works_or_without_a_key() {
        let http = Arc::new(FakeHttp::default());
        let suggester = ReplySuggester::new(http.clone(), keys(http.clone(), true, true));
        for state in [
            SessionState::Running,
            SessionState::Waiting,
            SessionState::Error,
        ] {
            assert_eq!(suggester.suggestion("s1", state, &conversation()), None);
        }
        let none = ReplySuggester::new(http.clone(), keys(http.clone(), false, false));
        assert_eq!(
            none.suggestion("s1", SessionState::Review, &conversation()),
            None
        );
        assert!(http.sent().is_empty());
    }

    #[test]
    fn the_setting_reads_in_english() {
        use crate::i18n::{Language, with_language};
        let both = with_language(Language::En, || {
            setting_detail(KeyState::Present, KeyState::Present)
        });
        assert!(
            both.starts_with("At the end of Claude’s turn")
                && both.contains("the last 3 messages sent to Claude")
                && both.contains("to Anthropic (Claude Haiku, which writes it)."),
            "{both}"
        );
    }

    #[test]
    fn the_setting_says_what_leaves_the_machine() {
        let both = setting_detail(KeyState::Present, KeyState::Present);
        assert!(
            both.contains("TypeSafe") && both.contains("Anthropic"),
            "{both}"
        );
        assert!(
            both.contains("3 derniers messages") && both.contains("200 caractères"),
            "{both}"
        );
        let jev = setting_detail(KeyState::Present, KeyState::Absent);
        assert!(
            jev.contains("TypeSafe") && !jev.contains("chez Anthropic"),
            "{jev}"
        );
        let haiku = setting_detail(KeyState::Absent, KeyState::Present);
        assert!(
            haiku.contains("Anthropic") && !haiku.contains("TypeSafe"),
            "{haiku}"
        );
        let none = setting_detail(KeyState::Absent, KeyState::Absent);
        assert!(none.ends_with("Sans clé, rien n'est envoyé."), "{none}");
        assert!(!none.contains('!'));
    }

    /// Real calls: `TYPESAFE_API_KEY=… ANTHROPIC_API_KEY=… cargo test -p mirador-core --
    /// --ignored live_reply`. Either key alone works. Spends a few hundred tokens; the keys are
    /// never printed.
    #[test]
    #[ignore]
    fn live_reply_suggestion() {
        let typesafe = std::env::var("TYPESAFE_API_KEY").ok();
        let anthropic = std::env::var("ANTHROPIC_API_KEY").ok();
        if typesafe.is_none() && anthropic.is_none() {
            eprintln!("no key set: skipped");
            return;
        }
        let http = crate::http::UreqClient::default();
        let lines = sample();
        if let Some(key) = &typesafe {
            let started = std::time::Instant::now();
            let verdict =
                jev::post(&http, key, jev_request(&lines)).and_then(|r| parse_jev_reply(&r));
            eprintln!("jev: {verdict:?} in {:?}", started.elapsed());
        }
        let started = std::time::Instant::now();
        let prompts = vec!["ok go".to_string(), "vas-y pour la suite".to_string()];
        let reply = suggest(
            &http,
            typesafe.as_deref(),
            anthropic.as_deref(),
            input(&lines, &prompts),
        );
        eprintln!("reply: {reply:?} in {:?}", started.elapsed());
    }
}
