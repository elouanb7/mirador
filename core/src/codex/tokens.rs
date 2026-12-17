//! The tokens Codex counts in a session's file: after each answer, a `token_count` event with
//! the session's total so far. What an answer used is what the total grew by: the same total is
//! written again when only the plan's limits moved.

use super::rollout::{self, Kind, Record, Turn};
use crate::transcript::tokens::TokenCount;
use memchr::memmem;
use serde_json::Value;

/// What one record adds.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// `gpt-5.5-codex`; empty before the first turn tells it.
    pub model: String,
    /// Milliseconds.
    pub at: Option<i64>,
    /// What an answer used; `None` for a line that only tells Codex was at work.
    pub used: Option<TokenCount>,
    /// The turn ended here.
    pub finished: bool,
}

/// Reads a session's records in order.
#[derive(Debug, Default)]
pub struct Meter {
    model: String,
    total: TokenCount,
}

impl Meter {
    pub fn step(&mut self, line: &[u8]) -> Option<Step> {
        // Most lines are outputs: only those of these types are decoded.
        let has = |needle: &[u8]| memmem::find(line, needle).is_some();
        let wanted = has(br#""turn_context""#)
            || has(br#""token_count""#)
            || has(br#""task_"#)
            || has(br#""turn_"#);
        if !wanted {
            return None;
        }
        let record = Record::parse(line)?;
        if record.kind == Kind::TurnContext {
            if let Some(model) = rollout::text(&record.payload, "model") {
                self.model = model.to_string();
            }
            return None;
        }
        let step = |meter: &Self, used, finished| {
            Some(Step {
                model: meter.model.clone(),
                at: record.at(),
                used,
                finished,
            })
        };
        if let Some(turn) = record.turn() {
            return step(self, None, turn != Turn::Started);
        }
        if record.kind != Kind::Event || record.name() != "token_count" {
            return None;
        }
        let total = count(&record.payload["info"]["total_token_usage"])?;
        let used = since(&self.total, &total);
        self.total = total;
        (used.total() > 0).then(|| step(self, Some(used), false))?
    }
}

/// Codex counts the cache within the input; Mirador, apart.
fn count(usage: &Value) -> Option<TokenCount> {
    let field = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    let input = usage.get("input_tokens")?.as_u64()?;
    let (read, written) = (
        field("cached_input_tokens"),
        field("cache_write_input_tokens"),
    );
    Some(TokenCount {
        input: input.saturating_sub(read).saturating_sub(written),
        output: field("output_tokens"),
        cache_read: read,
        cache_write: written,
        answers: 1,
        web_searches: 0,
    })
}

/// What was used between two totals. A total that went down starts anew.
fn since(before: &TokenCount, now: &TokenCount) -> TokenCount {
    if now.total() < before.total() {
        return *now;
    }
    TokenCount {
        input: now.input.saturating_sub(before.input),
        output: now.output.saturating_sub(before.output),
        cache_read: now.cache_read.saturating_sub(before.cache_read),
        cache_write: now.cache_write.saturating_sub(before.cache_write),
        answers: 1,
        web_searches: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::samples::{START, append, finished, meta, path, record, started, tokens};
    use crate::transcript::tokens::TokenMeter;
    use serde_json::json;

    #[test]
    fn an_answer_uses_what_the_total_grew_by() {
        let dir = tempfile::tempdir().unwrap();
        let path = path(dir.path(), 1);
        let model = |at, model: &str| record("turn_context", at, json!({"model": model}));
        append(
            &path,
            &[
                meta(1, "/w/app", json!({})),
                started(START),
                model(START, "gpt-5.5-codex"),
                tokens(START + 1_000, 10_000, 8_000, 500),
                // The plan's limits moved: the same total again.
                tokens(START + 1_500, 10_000, 8_000, 500),
                tokens(START + 2_000, 22_000, 18_000, 900),
                finished(START + 2_100, "Fait."),
            ],
        );
        let mut meter = TokenMeter::default();
        let (read, changed) = meter.update(&path);
        assert!(changed);
        let used = read.used;
        assert_eq!(
            (used.input, used.cache_read, used.output, used.answers),
            (4_000, 18_000, 900, 2)
        );
        // What the latest answer read.
        assert_eq!(read.context, Some(12_000));
        assert_eq!(read.main_model().as_deref(), Some("gpt-5.5-codex"));
        // No price, no figure that would read as « nothing ».
        assert_eq!(read.cost_short(), "—");
        assert_eq!(read.cost_label(), "tarif inconnu");
        assert!(read.cost_note().starts_with("Mirador ne connaît pas"));
        let minutes = meter.activity(&path, 0);
        assert_eq!(minutes.len(), 1);
        assert_eq!((minutes[0].tokens, minutes[0].answers), (22_900, 2));
        assert_eq!(minutes[0].main_finished, Some(true));
        assert!(!meter.update(&path).1, "nothing new");

        // Another model, a minute later: only what was appended is read.
        append(
            &path,
            &[
                started(START + 60_000),
                model(START + 60_000, "gpt-5.5"),
                tokens(START + 61_000, 23_000, 18_000, 1_000),
            ],
        );
        let (read, _) = meter.update(&path);
        assert_eq!(read.used.total(), 24_000);
        assert_eq!(read.by_model.len(), 2);
        assert_eq!(meter.activity(&path, 0)[1].main_finished, Some(false));
    }
}
