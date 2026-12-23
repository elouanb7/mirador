//! Which tool wrote a transcript, and so how its lines read. The readers of a conversation (the
//! thread, its links, the searches) take every tool's lines as [`Line`]s: a tool other than
//! Claude Code translates its own in its module (`codex::rollout`).

use super::Line;
use crate::codex::rollout::{self, Rollout};
use crate::model::AgentKind;
use memchr::memmem;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    ClaudeCode,
    /// The file of a subagent of Claude Code (`<session>/subagents/agent-<id>.jsonl`), read as
    /// the conversation it is, between the agent that started it and itself.
    ClaudeCodeAgent,
    Codex(Rollout),
}

impl Format {
    /// Told by the file's name; a Codex file's first line is read too.
    pub fn of(path: &Path) -> Self {
        if rollout::is_rollout(path) {
            Self::Codex(Rollout::of(path))
        } else if is_agent_file(path) {
            Self::ClaudeCodeAgent
        } else {
            Self::ClaudeCode
        }
    }

    pub fn agent(self) -> AgentKind {
        match self {
            Self::ClaudeCode | Self::ClaudeCodeAgent => AgentKind::ClaudeCode,
            Self::Codex(_) => AgentKind::Codex,
        }
    }

    /// What one line of the file, starting at `offset`, says. Codex writes a call and its
    /// result on the same line: it reads as several.
    pub fn lines(self, bytes: &[u8], offset: u64) -> Vec<Line> {
        match self {
            Self::ClaudeCode => Line::parse(bytes).into_iter().collect(),
            Self::ClaudeCodeAgent => Line::parse(bytes).map(Line::of_agent).into_iter().collect(),
            Self::Codex(rollout) => rollout.lines(bytes, offset),
        }
    }

    /// Most of a transcript is tools' outputs and images: only the lines that may hold a prompt
    /// or an answer are worth decoding for a search.
    pub fn may_hold_words(self, line: &[u8]) -> bool {
        if let Self::Codex(_) = self {
            return rollout::may_hold_words(line);
        }
        let has = |needle: &[u8]| memmem::find(line, needle).is_some();
        if has(br#""type":"assistant""#) {
            return has(br#""type":"text""#);
        }
        if has(br#""type":"attachment""#) {
            return has(br#""queued_command""#);
        }
        has(br#""type":"user""#) && !has(br#""tool_use_id""#)
    }
}

/// `<session>/subagents/agent-<id>.jsonl`.
fn is_agent_file(path: &Path) -> bool {
    let name = |path: Option<&Path>| Some(path?.file_name()?.to_str()?.to_string());
    name(path.parent()).as_deref() == Some("subagents")
        && name(Some(path)).is_some_and(|n| n.starts_with("agent-"))
}
