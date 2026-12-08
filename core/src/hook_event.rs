//! What Claude Code writes on a hook's standard input.
//!
//! Only the fields Mirador relies on are typed; the whole object is kept in `raw`, so a newer
//! Claude Code that adds fields does not break anything.

use serde_json::Value;
use std::path::PathBuf;

pub const SESSION_START: &str = "SessionStart";
pub const USER_PROMPT_SUBMIT: &str = "UserPromptSubmit";
pub const PERMISSION_REQUEST: &str = "PermissionRequest";
pub const PRE_TOOL_USE: &str = "PreToolUse";
pub const POST_TOOL_USE: &str = "PostToolUse";
pub const POST_TOOL_USE_FAILURE: &str = "PostToolUseFailure";
pub const NOTIFICATION: &str = "Notification";
pub const STOP: &str = "Stop";
pub const SUBAGENT_STOP: &str = "SubagentStop";
pub const SESSION_END: &str = "SessionEnd";

pub const ASK_USER_QUESTION: &str = "AskUserQuestion";
pub const EXIT_PLAN_MODE: &str = "ExitPlanMode";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum HookEventError {
    #[error("hook input is not a JSON object")]
    NotAnObject,
    #[error("hook input lacks `{0}`")]
    Missing(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct HookEvent {
    pub name: String,
    pub session_id: String,
    pub cwd: PathBuf,
    pub transcript_path: Option<PathBuf>,
    pub agent_id: Option<String>,
    pub raw: Value,
}

impl HookEvent {
    pub fn parse(raw: Value) -> Result<Self, HookEventError> {
        let object = raw.as_object().ok_or(HookEventError::NotAnObject)?;
        let text = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
        };
        let name = text("hook_event_name")
            .ok_or(HookEventError::Missing("hook_event_name"))?
            .to_string();
        let session_id = text("session_id")
            .ok_or(HookEventError::Missing("session_id"))?
            .to_string();
        let cwd = PathBuf::from(text("cwd").ok_or(HookEventError::Missing("cwd"))?);
        let transcript_path = text("transcript_path").map(PathBuf::from);
        let agent_id = text("agent_id").map(str::to_string);
        Ok(Self {
            name,
            session_id,
            cwd,
            transcript_path,
            agent_id,
            raw,
        })
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.raw.get(key).and_then(Value::as_str)
    }

    pub fn tool_name(&self) -> Option<&str> {
        self.text("tool_name")
    }

    pub fn tool_input(&self) -> Value {
        self.raw.get("tool_input").cloned().unwrap_or(Value::Null)
    }

    /// Only a permission request makes the hook wait for an answer.
    pub fn is_blocking(&self) -> bool {
        is_blocking_event(&self.name)
    }
}

pub fn is_blocking_event(name: &str) -> bool {
    name == PERMISSION_REQUEST
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_a_permission_request() {
        let event = HookEvent::parse(json!({
            "session_id": "abc", "cwd": "/work/app", "transcript_path": "/t.jsonl",
            "hook_event_name": "PermissionRequest", "tool_name": "Bash",
            "tool_input": {"command": "npm test"}, "future_field": 1
        }))
        .unwrap();
        assert_eq!(event.name, PERMISSION_REQUEST);
        assert!(event.is_blocking());
        assert_eq!(event.tool_name(), Some("Bash"));
        assert_eq!(event.tool_input()["command"], "npm test");
        assert_eq!(event.agent_id, None);
    }

    #[test]
    fn rejects_incomplete_input() {
        assert_eq!(
            HookEvent::parse(json!([1])),
            Err(HookEventError::NotAnObject)
        );
        assert_eq!(
            HookEvent::parse(json!({"hook_event_name": "Stop", "cwd": "/"})),
            Err(HookEventError::Missing("session_id"))
        );
    }
}
