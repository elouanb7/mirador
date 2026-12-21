//! Turns hook events into sessions and requests.
//!
//! | Event | Effect |
//! | --- | --- |
//! | SessionStart | creates the session, attaches it to its workspace by its cwd |
//! | UserPromptSubmit | « En cours », first prompt kept as title |
//! | PermissionRequest | creates a request (permission or question), « En attente », the hook waits |
//! | PostToolUse(Failure) | the matching request was settled in the editor; a STATUS.md written gives its « En cours » sections to the session |
//! | Notification | a wait no hook holds (MCP dialog…): a notice, « En attente »; a permission shown in the editor gets the call it is about |
//! | Stop | « À relire », summary from Claude's last message |
//! | SessionEnd | « Au repos », what was pending goes away with the session |

use crate::answer::{self, Answer, AnswerError, is_question_tool};
use crate::detect::attach;
use crate::hook_event::*;
use crate::model::{
    Channel, Request, RequestKind, RequestStatus, Session, SessionState, Snapshot, Workspace,
};
use crate::store::{Store, StoreError};
use crate::summary;
use crate::util::{first_line, truncate};
use serde_json::Value;

/// Sessions shown: those active in the last 7 days.
const SESSION_WINDOW_MS: i64 = 7 * 24 * 3600 * 1000;
/// A permission request shows (notch, window, sound) only once it has waited this long: one
/// settled in the editor or by Claude Code in the meantime never flashes by.
pub const REVEAL_DELAY_MS: i64 = 1000;
/// The same in auto mode, where Claude Code may settle the call itself (its classifier).
pub const REVEAL_DELAY_AUTO_MS: i64 = 3000;
/// A session's title: its first message, this long at most.
pub const MAX_TITLE_CHARS: usize = 80;
const MAX_REQUEST_TEXT_CHARS: usize = 4000;
/// A permission Claude Code shows in the editor is told by a `permission_prompt` notification
/// a few seconds after Mirador's hook let it go (in auto mode, about six). Only the calls let go
/// this recently can be the one it is about.
pub const EDITOR_PROMPT_WINDOW_MS: i64 = 2 * 60 * 1000;
/// Tool calls remembered as finished (`PostToolUse`), at most.
const MAX_FINISHED_CALLS: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("{}", tr!("Demande n° {0} introuvable.", .0))]
    NotFound(i64),
    #[error("{}", tr!("La demande n° {0} n'attend plus de réponse.", .0))]
    NotPending(i64),
    #[error(transparent)]
    Answer(#[from] AnswerError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// What the server must do after an event.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The request this hook must wait for.
    pub wait_for: Option<i64>,
    /// Pending requests settled in the editor: their hooks can stop waiting.
    pub settled: Vec<i64>,
    /// The new request shows after this many milliseconds: tell the app again then.
    pub reveal_in: Option<i64>,
    /// The session runs in a folder no workspace covers yet.
    pub unknown_folder: bool,
    /// A notice just arrived for a permission Claude Code shows in the editor: the server may
    /// bring the editor's window up (« Ramener l'éditeur quand une autorisation l'attend »).
    pub editor_prompt: Option<i64>,
}

/// A tool call Claude Code ran (`PostToolUse` or `PostToolUseFailure`): it no longer waits.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FinishedCall {
    session_id: String,
    agent_id: Option<String>,
    tool_name: Option<String>,
    tool_input: u64,
    at: i64,
}

pub struct Engine {
    store: Store,
    workspaces: Vec<Workspace>,
    /// The user's home folder: where the scratch folder is by default (`one_off`).
    home: std::path::PathBuf,
    /// When each recent permission request shows; kept in memory only (after a restart, what
    /// still waits shows at once).
    reveal_at: std::collections::HashMap<i64, i64>,
    /// The tool calls that ran lately, oldest first; in memory only. A call let go by the hook
    /// that ran is not the one a `permission_prompt` is about.
    finished: std::collections::VecDeque<FinishedCall>,
}

impl Engine {
    pub fn new(store: Store) -> Result<Self, StoreError> {
        let workspaces = store.workspaces()?;
        Ok(Self {
            store,
            workspaces,
            home: crate::paths::home(),
            reveal_at: Default::default(),
            finished: Default::default(),
        })
    }

    /// The home folder the scratch folder derives from (the server's, tests' own).
    pub fn set_home(&mut self, home: std::path::PathBuf) {
        self.home = home;
    }

    pub fn home(&self) -> &std::path::Path {
        &self.home
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The registry as last loaded (every workspace, hidden ones too).
    pub fn workspaces(&self) -> &[Workspace] {
        &self.workspaces
    }

    /// After a detection or a change in the registry: refresh the cached registry and attach
    /// every session again. A session follows the most precise workspace shown: hiding
    /// `Commissions/frontend` moves its sessions to `Commissions`, a new narrower workspace takes them.
    pub fn reload_workspaces(&mut self) -> Result<(), StoreError> {
        self.workspaces = self.store.workspaces()?;
        for mut session in self.store.all_sessions()? {
            let workspace_id = attach(&self.workspaces, &session.cwd);
            if workspace_id != session.workspace_id {
                session.workspace_id = workspace_id;
                self.store.save_session(&session)?;
            }
        }
        Ok(())
    }

    /// What the apps show. A request still in its reveal delay is left out, and its session
    /// keeps looking busy (« En cours ») rather than waiting. The sessions set apart from
    /// « Non classé » are named (`one_off`), and the pinned ones (`pins`); each session goes by
    /// the name Claude Code shows (`session_names`).
    pub fn snapshot(&self, now: i64) -> Result<Snapshot, StoreError> {
        self.snapshot_since(now - SESSION_WINDOW_MS, now)
    }

    /// [`Self::snapshot`] with the sessions active since `since`: all of them for 0.
    pub fn snapshot_since(&self, since: i64, now: i64) -> Result<Snapshot, StoreError> {
        let mut snapshot = self.store.snapshot(since)?;
        crate::one_off::apply(&self.store, &mut snapshot, &self.home)?;
        // Claude Code's names over the first prompts, and the pins (`session_names`, `pins`).
        crate::session_names::apply(&self.store, &mut snapshot)?;
        crate::pins::apply(&self.store, &mut snapshot)?;
        // Which session writes which « En cours » section of a STATUS.md.
        crate::task_owners::apply_to(&self.store, &mut snapshot)?;
        let hidden = |r: &Request| self.reveal_at.get(&r.id).is_some_and(|at| *at > now);
        let held: std::collections::HashSet<String> = snapshot
            .pending
            .iter()
            .filter(|r| hidden(r))
            .map(|r| r.session_id.clone())
            .collect();
        snapshot.pending.retain(|r| !hidden(r));
        for session in &mut snapshot.sessions {
            if session.state == SessionState::Waiting
                && held.contains(&session.session_id)
                && !snapshot
                    .pending
                    .iter()
                    .any(|r| r.session_id == session.session_id)
            {
                session.state = SessionState::Running;
            }
        }
        Ok(snapshot)
    }

    pub fn handle(
        &mut self,
        event: &HookEvent,
        entrypoint: Option<&str>,
        now: i64,
    ) -> Result<Outcome, StoreError> {
        let mut outcome = Outcome::default();
        let mut session = match self.store.session(&event.session_id)? {
            Some(session) => session,
            None => {
                let workspace_id = attach(&self.workspaces, &event.cwd);
                outcome.unknown_folder = workspace_id.is_none();
                Session {
                    session_id: event.session_id.clone(),
                    workspace_id,
                    title: None,
                    state: SessionState::Idle,
                    cwd: event.cwd.clone(),
                    transcript_path: None,
                    entrypoint: None,
                    started_at: now,
                    last_activity_at: now,
                    summary: None,
                    ended_at: None,
                    last_prompt_at: None,
                    agent: Default::default(),
                    mode: None,
                }
            }
        };
        session.last_activity_at = now;
        if session.entrypoint.is_none() {
            session.entrypoint = entrypoint.map(str::to_string);
        }
        if event.transcript_path.is_some() {
            session.transcript_path = event.transcript_path.clone();
        }
        // A subagent's own mode says nothing of the session's.
        if event.agent_id.is_none()
            && let Some(mode) = event
                .text("permission_mode")
                .and_then(crate::model::PermissionMode::parse)
        {
            session.mode = Some(mode);
        }
        // The session must exist before a request can point to it.
        self.store.save_session(&session)?;
        // Seen in its transcript until now: the hooks decide from here on.
        self.store.mark_session_hooked(&session.session_id)?;

        match event.name.as_str() {
            SESSION_START => {
                session.ended_at = None;
            }
            USER_PROMPT_SUBMIT => {
                self.settle(&session.session_id, |_| true, now, &mut outcome)?;
                session.state = SessionState::Running;
                session.ended_at = None;
                session.last_prompt_at = Some(now);
                if session.title.is_none() {
                    // Not a note from Claude Code (`<task-notification>`) nor a slash command.
                    session.title = event
                        .text("prompt")
                        .and_then(crate::transcript::typed_prompt)
                        .map(|p| first_line(&p, MAX_TITLE_CHARS))
                        .filter(|t| !t.is_empty());
                }
            }
            PERMISSION_REQUEST => {
                self.settle(
                    &session.session_id,
                    |r| notice_moved_past(r, &event.agent_id),
                    now,
                    &mut outcome,
                )?;
                let id = self.store.insert_request(&new_request(event, now))?;
                outcome.wait_for = Some(id);
                let delay = match event.text("permission_mode") {
                    Some("auto") => REVEAL_DELAY_AUTO_MS,
                    _ => REVEAL_DELAY_MS,
                };
                self.reveal_at.retain(|_, at| *at > now - 60_000);
                self.reveal_at.insert(id, now + delay);
                outcome.reveal_in = Some(delay);
                session.state = SessionState::Waiting;
            }
            PRE_TOOL_USE => {
                if self
                    .store
                    .pending_for_session(&session.session_id)?
                    .is_empty()
                {
                    session.state = SessionState::Running;
                }
            }
            POST_TOOL_USE | POST_TOOL_USE_FAILURE => {
                let tool = event.tool_name();
                let input = event.tool_input();
                self.remember_finished(event, now);
                // An « En cours » section of a STATUS.md written: the session's own.
                crate::task_owners::record(&self.store, &self.workspaces, event, now)?;
                let pending = self.store.pending_for_session(&session.session_id)?;
                let same_agent = |r: &Request| r.agent_id == event.agent_id;
                let exact = pending.iter().any(|r| {
                    same_agent(r) && r.tool_name.as_deref() == tool && r.tool_input == input
                });
                // Exact match first; otherwise the only pending call of that tool for that agent.
                let by_tool = pending
                    .iter()
                    .filter(|r| same_agent(r) && r.tool_name.as_deref() == tool)
                    .count()
                    == 1;
                self.settle(
                    &session.session_id,
                    |r| {
                        notice_moved_past(r, &event.agent_id)
                            || (same_agent(r)
                                && r.tool_name.as_deref() == tool
                                && (r.tool_input == input || (!exact && by_tool)))
                    },
                    now,
                    &mut outcome,
                )?;
                if self
                    .store
                    .pending_for_session(&session.session_id)?
                    .is_empty()
                {
                    session.state = SessionState::Running;
                }
            }
            NOTIFICATION => {
                let kind = event.text("notification_type");
                let waits = matches!(
                    kind,
                    Some("permission_prompt" | "elicitation_dialog" | "agent_needs_input")
                );
                if waits
                    && self
                        .store
                        .pending_for_session(&session.session_id)?
                        .is_empty()
                {
                    let message = event
                        .text("message")
                        .unwrap_or("Claude attend une réponse.");
                    let mut notice = Request {
                        kind: RequestKind::Notice,
                        tool_name: None,
                        tool_input: Value::Null,
                        suggestions: Vec::new(),
                        text: truncate(message, MAX_REQUEST_TEXT_CHARS),
                        ..new_request(event, now)
                    };
                    // A permission the editor shows: given there only. Its call, when known,
                    // makes the card read like a permission (never with Autoriser).
                    if kind == Some("permission_prompt") {
                        notice.in_editor = true;
                        if let Some(call) = self.editor_prompt_call(event, message, now)? {
                            notice.agent_id = call.agent_id;
                            notice.tool_name = call.tool_name;
                            notice.tool_input = call.tool_input;
                            notice.text = call.text;
                        }
                    }
                    let id = self.store.insert_request(&notice)?;
                    if notice.in_editor {
                        outcome.editor_prompt = Some(id);
                    }
                    session.state = SessionState::Waiting;
                }
            }
            STOP => {
                self.settle(
                    &session.session_id,
                    |r| r.agent_id.is_none() || r.kind == RequestKind::Notice,
                    now,
                    &mut outcome,
                )?;
                let still_waiting = !self
                    .store
                    .pending_for_session(&session.session_id)?
                    .is_empty();
                session.state = if still_waiting {
                    SessionState::Waiting
                } else {
                    SessionState::Review
                };
                let message = event
                    .text("last_assistant_message")
                    .map(str::to_string)
                    .or_else(|| {
                        session
                            .transcript_path
                            .as_deref()
                            .and_then(summary::last_assistant_text)
                    });
                if let Some(text) = message.as_deref().and_then(summary::summarize) {
                    session.summary = Some(text);
                }
            }
            SUBAGENT_STOP => {
                let agent = event.agent_id.clone();
                self.settle(
                    &session.session_id,
                    |r| r.agent_id == agent,
                    now,
                    &mut outcome,
                )?;
            }
            SESSION_END => {
                let pending = self.store.pending_for_session(&session.session_id)?;
                for request in pending {
                    self.store.close_request(
                        request.id,
                        RequestStatus::Expired,
                        None,
                        None,
                        now,
                    )?;
                    outcome.settled.push(request.id);
                }
                session.state = SessionState::Idle;
                session.ended_at = Some(now);
            }
            _ => {}
        }
        self.store.save_session(&session)?;
        // An issue launched from Mirador waits for this session (Linear, V1.1).
        crate::linear::links::on_event(&self.store, event, &session, now)?;
        Ok(outcome)
    }

    /// The permission a `permission_prompt` notification is about: Mirador's hook let it go
    /// (« settled in the editor », though Claude Code then showed it there), so the request it
    /// made holds the call. The candidates are the session's permissions closed that way in the
    /// last [`EDITOR_PROMPT_WINDOW_MS`]: by the notification's agent when it names one, of the
    /// tool its message names (« …permission to use Bash »), whose call has not run since nor
    /// been shown on an earlier notice. One call left: that one. None, or several different
    /// calls: none, rather than a guess (the card then keeps Claude Code's words).
    fn editor_prompt_call(
        &self,
        event: &HookEvent,
        message: &str,
        now: i64,
    ) -> Result<Option<Request>, StoreError> {
        let since = now - EDITOR_PROMPT_WINDOW_MS;
        let recent = self
            .store
            .session_requests_since(&event.session_id, since)?;
        let named_tool = prompt_tool(message);
        let shown = |r: &Request| {
            recent.iter().any(|n| {
                n.is_editor_prompt_of_a_call() && n.received_at >= r.received_at && n.same_call(r)
            })
        };
        // Most recently received first (the store's order).
        let candidates: Vec<&Request> = recent
            .iter()
            .filter(|r| {
                r.kind == RequestKind::Permission
                    && r.status == RequestStatus::ResolvedElsewhere
                    && r.answered_at.is_some_and(|at| (since..=now).contains(&at))
                    && event
                        .agent_id
                        .as_ref()
                        .is_none_or(|a| r.agent_id.as_ref() == Some(a))
                    && r.tool_name
                        .as_deref()
                        .is_some_and(|tool| named_tool.is_none_or(|n| tool_named(n, tool)))
                    && !shown(r)
                    && !self.has_run(r)
            })
            .collect();
        let Some(first) = candidates.first() else {
            return Ok(None);
        };
        if candidates.iter().any(|r| !r.same_call(first)) {
            return Ok(None);
        }
        Ok(Some((*first).clone()))
    }

    /// Keeps a finished tool call in mind for [`EDITOR_PROMPT_WINDOW_MS`].
    fn remember_finished(&mut self, event: &HookEvent, now: i64) {
        while self.finished.front().is_some_and(|c| {
            c.at < now - EDITOR_PROMPT_WINDOW_MS || self.finished.len() >= MAX_FINISHED_CALLS
        }) {
            self.finished.pop_front();
        }
        self.finished.push_back(FinishedCall {
            session_id: event.session_id.clone(),
            agent_id: event.agent_id.clone(),
            tool_name: event.tool_name().map(str::to_string),
            tool_input: input_hash(&event.tool_input()),
            at: now,
        });
    }

    /// The request's call ran after it was made.
    fn has_run(&self, request: &Request) -> bool {
        let input = input_hash(&request.tool_input);
        self.finished.iter().any(|c| {
            c.session_id == request.session_id
                && c.agent_id == request.agent_id
                && c.tool_name == request.tool_name
                && c.tool_input == input
                && c.at >= request.received_at
        })
    }

    /// Closes the session's pending requests that match: they were answered in the editor.
    fn settle(
        &self,
        session_id: &str,
        matches: impl Fn(&Request) -> bool,
        now: i64,
        outcome: &mut Outcome,
    ) -> Result<(), StoreError> {
        for request in self.store.pending_for_session(session_id)? {
            if matches(&request)
                && self.store.close_request(
                    request.id,
                    RequestStatus::ResolvedElsewhere,
                    None,
                    Some(Channel::Editor),
                    now,
                )?
            {
                outcome.settled.push(request.id);
            }
        }
        Ok(())
    }

    /// Records the user's answer and returns what the hook must print (`None`: no decision).
    pub fn answer(
        &mut self,
        request_id: i64,
        answer: &Answer,
        channel: Channel,
        now: i64,
    ) -> Result<Option<Value>, EngineError> {
        let request = self
            .store
            .request(request_id)?
            .ok_or(EngineError::NotFound(request_id))?;
        if request.status != RequestStatus::Pending {
            return Err(EngineError::NotPending(request_id));
        }
        let output = answer::render(&request, answer)?;
        let status = if output.is_some() {
            RequestStatus::Answered
        } else {
            RequestStatus::Released
        };
        let recorded = serde_json::to_value(answer).unwrap_or(Value::Null);
        if !self
            .store
            .close_request(request_id, status, Some(&recorded), Some(channel), now)?
        {
            return Err(EngineError::NotPending(request_id));
        }
        if let Answer::AllowAlways { suggestion } = answer {
            if let Some(rule) = request.suggestions.get(*suggestion) {
                self.store.insert_rule(rule, request_id, now)?;
            }
        }
        if let Some(mut session) = self.store.session(&request.session_id)? {
            session.last_activity_at = now;
            if status == RequestStatus::Answered
                && self
                    .store
                    .pending_for_session(&session.session_id)?
                    .is_empty()
            {
                session.state = SessionState::Running;
            }
            self.store.save_session(&session)?;
        }
        Ok(output)
    }

    /// The request was answered in the editor while its hook waited (the hook saw the approved
    /// command start). True when it was still pending.
    pub fn answered_in_editor(&mut self, request_id: i64, now: i64) -> Result<bool, StoreError> {
        let Some(request) = self.store.request(request_id)? else {
            return Ok(false);
        };
        let closed = self.store.close_request(
            request_id,
            RequestStatus::ResolvedElsewhere,
            None,
            Some(Channel::Editor),
            now,
        )?;
        if closed {
            if let Some(mut session) = self.store.session(&request.session_id)? {
                session.last_activity_at = now;
                if self
                    .store
                    .pending_for_session(&session.session_id)?
                    .is_empty()
                {
                    session.state = SessionState::Running;
                }
                self.store.save_session(&session)?;
            }
        }
        Ok(closed)
    }

    /// The hook went away without a decision (Claude Code timeout, session killed).
    pub fn expire(&mut self, request_id: i64, now: i64) -> Result<(), StoreError> {
        self.store
            .close_request(request_id, RequestStatus::Expired, None, None, now)?;
        Ok(())
    }
}

/// Whether an event of `agent` (`None`: the main agent) tells that Claude moved past a notice.
/// A permission waiting in the editor whose call is known goes with that call's agent only:
/// another agent working meanwhile (parallel subagents) does not tell it was given. Any other
/// notice goes as soon as the session moves.
fn notice_moved_past(request: &Request, agent: &Option<String>) -> bool {
    request.kind == RequestKind::Notice
        && (!request.is_editor_prompt_of_a_call() || request.agent_id == *agent)
}

/// The tool a `permission_prompt` names: « Claude needs your permission to use Bash » → `Bash`.
pub(crate) fn prompt_tool(message: &str) -> Option<&str> {
    const MARK: &str = "permission to use ";
    let start = message.find(MARK)? + MARK.len();
    let tool = message[start..]
        .trim()
        .trim_end_matches(['.', '?', '!'])
        .trim();
    (!tool.is_empty()).then_some(tool)
}

/// Whether the tool a message names is `tool`. Claude Code may name an MCP tool by its server
/// and name (« linear - get_issue (MCP) ») rather than `mcp__linear__get_issue`.
fn tool_named(named: &str, tool: &str) -> bool {
    if named == tool {
        return true;
    }
    match tool.strip_prefix("mcp__").and_then(|r| r.split_once("__")) {
        Some((server, name)) => {
            let named = named.to_lowercase();
            named.contains(&server.to_lowercase()) && named.contains(&name.to_lowercase())
        }
        None => false,
    }
}

/// A tool input, for comparing calls without keeping them.
fn input_hash(input: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    input.to_string().hash(&mut hasher);
    hasher.finish()
}

fn new_request(event: &HookEvent, now: i64) -> Request {
    let tool_name = event.tool_name().map(str::to_string);
    let tool_input = event.tool_input();
    let kind = if is_question_tool(tool_name.as_deref()) {
        RequestKind::Question
    } else {
        RequestKind::Permission
    };
    let suggestions = event
        .raw
        .get("permission_suggestions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Request {
        id: 0,
        session_id: event.session_id.clone(),
        agent_id: event.agent_id.clone(),
        kind,
        text: truncate(
            &describe(tool_name.as_deref(), &tool_input),
            MAX_REQUEST_TEXT_CHARS,
        ),
        tool_name,
        tool_input,
        suggestions,
        received_at: now,
        status: RequestStatus::Pending,
        answer: None,
        answered_at: None,
        channel: None,
        in_editor: false,
    }
}

/// One line for the card. A command is shown as is: it is what the user authorizes.
pub fn describe(tool: Option<&str>, input: &Value) -> String {
    let field = |key: &str| input.get(key).and_then(Value::as_str).map(str::to_string);
    let text = match tool.unwrap_or_default() {
        "Bash" => field("command"),
        "Edit" | "MultiEdit" | "Write" | "Read" => field("file_path"),
        "NotebookEdit" => field("notebook_path"),
        "WebFetch" => field("url"),
        "WebSearch" => field("query"),
        "Glob" | "Grep" => field("pattern"),
        "Task" | "Agent" => field("description"),
        ASK_USER_QUESTION => {
            let questions = answer::questions(input);
            questions.first().map(|q| match questions.len() {
                1 => q.question.clone(),
                n => format!("{} (+{} questions)", q.question, n - 1),
            })
        }
        EXIT_PLAN_MODE => field("plan").map(|p| first_line(&p, 200)),
        _ => None,
    };
    text.unwrap_or_else(|| match input {
        Value::Null => String::new(),
        other => other.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Candidate;
    use crate::model::WorkspaceStatus;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn event(name: &str, extra: Value) -> HookEvent {
        let mut raw = json!({
            "session_id": "s1", "cwd": "/w/app/src", "transcript_path": "/t/s1.jsonl",
            "hook_event_name": name
        });
        for (k, v) in extra.as_object().unwrap() {
            raw[k] = v.clone();
        }
        HookEvent::parse(raw).unwrap()
    }

    fn engine() -> Engine {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_candidates(
                &[Candidate {
                    key: PathBuf::from("/w/app"),
                    name: "app".into(),
                    folders: vec![PathBuf::from("/w/app")],
                    ..Candidate::default()
                }],
                0,
            )
            .unwrap();
        Engine::new(store).unwrap()
    }

    fn state(engine: &Engine) -> SessionState {
        engine.store().session("s1").unwrap().unwrap().state
    }

    fn bash(command: &str) -> Value {
        json!({"tool_name": "Bash", "tool_input": {"command": command},
               "permission_suggestions": [{"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": command}],
                                           "behavior": "allow", "destination": "localSettings"}]})
    }

    #[test]
    fn a_note_from_claude_code_is_no_title() {
        let mut e = engine();
        let title = |e: &Engine| e.store().session("s1").unwrap().unwrap().title;
        for (at, prompt) in [
            (
                1,
                "<task-notification>\n<task-id>b1</task-id>\n</task-notification>",
            ),
            (2, "<command-name>/rename</command-name>"),
            (3, "<system-reminder>x</system-reminder>"),
            (
                3,
                "<cross-session-message from=\"uds:/tmp/cc-socks/1.sock\">\nBonjour\n</cross-session-message>",
            ),
        ] {
            e.handle(
                &event(USER_PROMPT_SUBMIT, json!({"prompt": prompt})),
                None,
                at,
            )
            .unwrap();
            assert_eq!(title(&e), None, "{prompt}");
        }
        e.handle(
            &event(
                USER_PROMPT_SUBMIT,
                json!({"prompt": "<pasted_content id=\"412f\">\nRefais le menu\nsuite"}),
            ),
            None,
            4,
        )
        .unwrap();
        assert_eq!(title(&e).as_deref(), Some("Refais le menu"));
    }

    #[test]
    fn a_session_goes_through_its_states() {
        let mut e = engine();
        let start = e
            .handle(
                &event(SESSION_START, json!({"source": "startup"})),
                Some("claude-vscode"),
                1,
            )
            .unwrap();
        assert!(!start.unknown_folder);
        let session = e.store().session("s1").unwrap().unwrap();
        assert_eq!(session.workspace_id, Some(1));
        assert_eq!(session.entrypoint.as_deref(), Some("claude-vscode"));
        assert_eq!(session.state, SessionState::Idle);

        e.handle(
            &event(
                USER_PROMPT_SUBMIT,
                json!({"prompt": "\nAjoute l'export CSV\net le reste"}),
            ),
            None,
            2,
        )
        .unwrap();
        assert_eq!(state(&e), SessionState::Running);
        assert_eq!(
            e.store().session("s1").unwrap().unwrap().title.as_deref(),
            Some("Ajoute l'export CSV")
        );

        let asked = e
            .handle(&event(PERMISSION_REQUEST, bash("npm run migrate")), None, 3)
            .unwrap();
        let id = asked.wait_for.unwrap();
        assert_eq!(state(&e), SessionState::Waiting);
        let request = e.store().request(id).unwrap().unwrap();
        assert_eq!(request.text, "npm run migrate");
        assert_eq!(request.kind, RequestKind::Permission);
        assert_eq!(request.suggestions.len(), 1);

        let output = e
            .answer(id, &Answer::AllowAlways { suggestion: 0 }, Channel::Cli, 4)
            .unwrap();
        assert!(output.unwrap()["hookSpecificOutput"]["decision"]["updatedPermissions"].is_array());
        assert_eq!(state(&e), SessionState::Running);
        assert!(matches!(
            e.answer(id, &Answer::Allow, Channel::Cli, 5),
            Err(EngineError::NotPending(_))
        ));

        e.handle(
            &event(STOP, json!({"last_assistant_message": "Voilà.\nFait — Export ajouté.\nÀ valider — Colonnes.\nSuite — Filtres."})),
            None,
            6,
        )
        .unwrap();
        let session = e.store().session("s1").unwrap().unwrap();
        assert_eq!(session.state, SessionState::Review);
        assert!(
            session
                .summary
                .unwrap()
                .starts_with("Fait — Export ajouté.")
        );

        e.handle(&event(SESSION_END, json!({"reason": "other"})), None, 7)
            .unwrap();
        let session = e.store().session("s1").unwrap().unwrap();
        assert_eq!(session.state, SessionState::Idle);
        assert_eq!(session.ended_at, Some(7));
    }

    #[test]
    fn a_request_answered_in_the_editor_is_settled() {
        let mut e = engine();
        let id = e
            .handle(&event(PERMISSION_REQUEST, bash("ls -la")), None, 1)
            .unwrap()
            .wait_for
            .unwrap();
        let other = e
            .handle(&event(PERMISSION_REQUEST, bash("pwd")), None, 2)
            .unwrap()
            .wait_for
            .unwrap();
        let done = e
            .handle(
                &event(
                    POST_TOOL_USE,
                    json!({"tool_name": "Bash", "tool_input": {"command": "ls -la"}}),
                ),
                None,
                3,
            )
            .unwrap();
        assert_eq!(done.settled, vec![id]);
        let request = e.store().request(id).unwrap().unwrap();
        assert_eq!(request.status, RequestStatus::ResolvedElsewhere);
        assert_eq!(request.channel, Some(Channel::Editor));
        assert_eq!(
            state(&e),
            SessionState::Waiting,
            "the other request still waits"
        );

        let stop = e.handle(&event(STOP, json!({})), None, 4).unwrap();
        assert_eq!(stop.settled, vec![other]);
        assert_eq!(state(&e), SessionState::Review);
    }

    #[test]
    fn subagents_only_settle_their_own_requests() {
        let mut e = engine();
        let mut ask = bash("make");
        ask["agent_id"] = json!("agent-1");
        let sub = e
            .handle(&event(PERMISSION_REQUEST, ask), None, 1)
            .unwrap()
            .wait_for
            .unwrap();
        let main = e
            .handle(&event(PERMISSION_REQUEST, bash("make")), None, 2)
            .unwrap()
            .wait_for
            .unwrap();
        let done = e
            .handle(
                &event(
                    POST_TOOL_USE,
                    json!({"tool_name": "Bash", "tool_input": {"command": "make"}}),
                ),
                None,
                3,
            )
            .unwrap();
        assert_eq!(done.settled, vec![main]);
        let sub_done = e
            .handle(
                &event(SUBAGENT_STOP, json!({"agent_id": "agent-1"})),
                None,
                4,
            )
            .unwrap();
        assert_eq!(sub_done.settled, vec![sub]);
    }

    #[test]
    fn questions_and_notices() {
        let mut e = engine();
        let input = json!({"questions": [{"question": "Quelle couleur ?", "header": "Couleur",
            "options": [{"label": "Orange"}, {"label": "Gris"}], "multiSelect": false}]});
        let id = e
            .handle(
                &event(
                    PERMISSION_REQUEST,
                    json!({"tool_name": "AskUserQuestion", "tool_input": input}),
                ),
                None,
                1,
            )
            .unwrap()
            .wait_for
            .unwrap();
        let request = e.store().request(id).unwrap().unwrap();
        assert_eq!(request.kind, RequestKind::Question);
        assert_eq!(request.text, "Quelle couleur ?");
        let answers = BTreeMap::from([("Quelle couleur ?".to_string(), "Gris".to_string())]);
        let output = e
            .answer(id, &Answer::Answers { answers }, Channel::Notch, 2)
            .unwrap()
            .unwrap();
        assert_eq!(
            output["hookSpecificOutput"]["decision"]["updatedInput"]["answers"]["Quelle couleur ?"],
            "Gris"
        );

        e.handle(&event(NOTIFICATION, json!({"notification_type": "elicitation_dialog", "message": "Le serveur MCP demande un jeton"})), None, 3)
            .unwrap();
        let pending = e.store().pending_for_session("s1").unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].kind, RequestKind::Notice);
        assert_eq!(state(&e), SessionState::Waiting);
        e.handle(
            &event(NOTIFICATION, json!({"notification_type": "idle_prompt"})),
            None,
            4,
        )
        .unwrap();
        assert_eq!(e.store().pending_for_session("s1").unwrap().len(), 1);
        e.handle(&event(USER_PROMPT_SUBMIT, json!({"prompt": "ok"})), None, 5)
            .unwrap();
        assert!(e.store().pending_for_session("s1").unwrap().is_empty());
    }

    #[test]
    fn a_session_goes_by_the_mode_its_last_event_told() {
        use crate::model::PermissionMode;
        let mut e = engine();
        let mode = |e: &Engine| e.store().session("s1").unwrap().unwrap().mode;
        e.handle(&event(SESSION_START, json!({})), None, 10)
            .unwrap();
        assert_eq!(mode(&e), None);
        let told = json!({"prompt": "Corrige", "permission_mode": "acceptEdits"});
        e.handle(&event(USER_PROMPT_SUBMIT, told), None, 20)
            .unwrap();
        assert_eq!(mode(&e), Some(PermissionMode::AcceptEdits));
        // A subagent's own mode, then an event that says nothing.
        let subagent = json!({"tool_name": "Read", "agent_id": "a1",
                              "permission_mode": "bypassPermissions"});
        e.handle(&event(PRE_TOOL_USE, subagent), None, 30).unwrap();
        e.handle(&event(PRE_TOOL_USE, json!({"tool_name": "Read"})), None, 40)
            .unwrap();
        assert_eq!(mode(&e), Some(PermissionMode::AcceptEdits));
    }

    /// Claude Code's notification for a permission it shows in the editor.
    fn permission_prompt(tool: &str) -> HookEvent {
        event(
            NOTIFICATION,
            json!({"notification_type": "permission_prompt",
                   "message": format!("Claude needs your permission to use {tool}")}),
        )
    }

    /// A subagent's call, let go by the hook as if settled in the editor (`answered_in_editor`).
    fn let_go(e: &mut Engine, agent: Option<&str>, command: &str, at: i64) -> i64 {
        let mut ask = bash(command);
        ask["permission_mode"] = json!("auto");
        if let Some(agent) = agent {
            ask["agent_id"] = json!(agent);
        }
        let id = e
            .handle(&event(PERMISSION_REQUEST, ask), None, at)
            .unwrap()
            .wait_for
            .unwrap();
        assert!(e.answered_in_editor(id, at + 800).unwrap());
        id
    }

    fn finished(e: &mut Engine, agent: Option<&str>, tool_input: Value, tool: &str, at: i64) {
        let mut raw = json!({"tool_name": tool, "tool_input": tool_input});
        if let Some(agent) = agent {
            raw["agent_id"] = json!(agent);
        }
        e.handle(&event(POST_TOOL_USE, raw), None, at).unwrap();
    }

    #[test]
    fn a_permission_shown_in_the_editor_gets_the_call_the_hook_let_go() {
        let mut e = engine();
        e.handle(
            &event(USER_PROMPT_SUBMIT, json!({"prompt": "Migre"})),
            None,
            500,
        )
        .unwrap();
        let asked = let_go(&mut e, Some("agent-1"), "npm run migrate", 1_000);
        assert!(e.store().pending_for_session("s1").unwrap().is_empty());

        // Six seconds later Claude Code says the editor waits for a permission.
        let outcome = e.handle(&permission_prompt("Bash"), None, 7_000).unwrap();
        let pending = e.store().pending_for_session("s1").unwrap();
        assert_eq!(pending.len(), 1);
        let notice = &pending[0];
        assert_eq!(outcome.editor_prompt, Some(notice.id));
        assert_eq!(notice.kind, RequestKind::Notice);
        assert!(notice.in_editor, "to give in the editor");
        assert_eq!(notice.tool_name.as_deref(), Some("Bash"));
        assert_eq!(notice.tool_input, json!({"command": "npm run migrate"}));
        assert_eq!(notice.text, "npm run migrate");
        assert_eq!(
            notice.agent_id.as_deref(),
            Some("agent-1"),
            "the subagent's"
        );
        assert!(
            notice.suggestions.is_empty(),
            "nothing to « always allow » from here"
        );
        assert_ne!(notice.id, asked);
        let words = crate::present::request_words(notice);
        assert_eq!(words.sentence, "Claude veut lancer une commande.");
        assert_eq!(words.detail.as_deref(), Some("npm run migrate"));
        assert_eq!(state(&e), SessionState::Waiting);
        // Never answerable: only handed back to the editor.
        assert!(
            e.answer(notice.id, &Answer::Allow, Channel::Notch, 7_100)
                .is_err()
        );

        // The main agent working meanwhile does not tell it was given.
        finished(
            &mut e,
            None,
            json!({"file_path": "/w/app/a.rs"}),
            "Read",
            8_000,
        );
        e.handle(&event(PERMISSION_REQUEST, bash("ls")), None, 8_500)
            .unwrap();
        let ids: Vec<i64> = e
            .store()
            .pending_for_session("s1")
            .unwrap()
            .iter()
            .map(|r| r.id)
            .collect();
        assert!(ids.contains(&notice.id), "still waits in the editor");
        // Its agent running the command does: given in the editor.
        let mut raw = json!({"tool_name": "Bash", "tool_input": {"command": "npm run migrate"},
                             "agent_id": "agent-1"});
        raw["tool_response"] = json!({"stdout": "ok"});
        let done = e.handle(&event(POST_TOOL_USE, raw), None, 20_000).unwrap();
        assert_eq!(done.settled, vec![notice.id]);
        assert_eq!(
            e.store().request(notice.id).unwrap().unwrap().status,
            RequestStatus::ResolvedElsewhere
        );
    }

    #[test]
    fn a_permission_prompt_without_a_call_let_go_lately_keeps_claude_codes_words() {
        let mut e = engine();
        // Let go three minutes before: too long ago.
        let_go(&mut e, None, "npm run migrate", 1_000);
        let outcome = e
            .handle(&permission_prompt("Bash"), None, 1_000 + 3 * 60_000)
            .unwrap();
        let pending = e.store().pending_for_session("s1").unwrap();
        assert_eq!(pending.len(), 1);
        let notice = &pending[0];
        assert!(notice.in_editor);
        assert_eq!(outcome.editor_prompt, Some(notice.id));
        assert_eq!(notice.tool_name, None);
        assert_eq!(notice.text, "Claude needs your permission to use Bash");
        assert_eq!(notice.agent_id, None);
        // As before: any step of the session moves past it.
        let mut raw = json!({"tool_name": "Read", "tool_input": {"file_path": "/a"}});
        raw["agent_id"] = json!("agent-2");
        let done = e.handle(&event(POST_TOOL_USE, raw), None, 200_000).unwrap();
        assert_eq!(done.settled, vec![notice.id]);

        // Another kind of wait is no permission to give in the editor.
        let outcome = e
            .handle(
                &event(
                    NOTIFICATION,
                    json!({"notification_type": "elicitation_dialog", "message": "Jeton MCP"}),
                ),
                None,
                300_000,
            )
            .unwrap();
        assert_eq!(outcome.editor_prompt, None);
        assert!(!e.store().pending_for_session("s1").unwrap()[0].in_editor);
    }

    #[test]
    fn a_permission_prompt_never_guesses_between_calls() {
        let mut e = engine();
        // Two calls let go, neither has run: which one waits is not known.
        let_go(&mut e, Some("agent-1"), "npm run migrate", 1_000);
        let_go(&mut e, Some("agent-2"), "rm -rf build", 2_000);
        e.handle(&permission_prompt("Bash"), None, 8_000).unwrap();
        let notice = e.store().pending_for_session("s1").unwrap().remove(0);
        assert!(notice.in_editor);
        assert_eq!(notice.tool_name, None, "no guess");
        e.handle(
            &event(USER_PROMPT_SUBMIT, json!({"prompt": "go"})),
            None,
            9_000,
        )
        .unwrap();

        // One of them ran (the classifier allowed it): the other is the one waiting.
        let mut e = engine();
        let_go(&mut e, Some("agent-1"), "npm run migrate", 1_000);
        let_go(&mut e, Some("agent-2"), "cargo build", 2_000);
        finished(
            &mut e,
            Some("agent-2"),
            json!({"command": "cargo build"}),
            "Bash",
            5_000,
        );
        e.handle(&permission_prompt("Bash"), None, 8_000).unwrap();
        let notice = e.store().pending_for_session("s1").unwrap().remove(0);
        assert_eq!(notice.text, "npm run migrate");
        assert_eq!(notice.agent_id.as_deref(), Some("agent-1"));

        // Shown once: the next prompt is not that call again.
        e.handle(
            &event(SUBAGENT_STOP, json!({"agent_id": "agent-1"})),
            None,
            9_000,
        )
        .unwrap();
        assert!(e.store().pending_for_session("s1").unwrap().is_empty());
        e.handle(&permission_prompt("Bash"), None, 10_000).unwrap();
        let again = e.store().pending_for_session("s1").unwrap().remove(0);
        assert_eq!(again.tool_name, None);
        e.handle(&event(STOP, json!({})), None, 11_000).unwrap();

        // The tool the message names must be the call's.
        let mut e = engine();
        let_go(&mut e, None, "npm run migrate", 1_000);
        e.handle(&permission_prompt("Write"), None, 7_000).unwrap();
        let other_tool = e.store().pending_for_session("s1").unwrap().remove(0);
        assert_eq!(other_tool.tool_name, None);
        // A notification that names its agent only takes that agent's call.
        let mut e = engine();
        let_go(&mut e, Some("agent-1"), "npm run migrate", 1_000);
        let mut prompt = permission_prompt("Bash").raw;
        prompt["agent_id"] = json!("agent-2");
        e.handle(&HookEvent::parse(prompt).unwrap(), None, 7_000)
            .unwrap();
        let other_agent = e.store().pending_for_session("s1").unwrap().remove(0);
        assert_eq!(other_agent.tool_name, None);
    }

    #[test]
    fn reads_the_tool_a_permission_prompt_names() {
        assert_eq!(
            prompt_tool("Claude needs your permission to use Bash"),
            Some("Bash")
        );
        assert_eq!(
            prompt_tool("Claude needs your permission to use linear - get_issue (MCP)."),
            Some("linear - get_issue (MCP)")
        );
        assert_eq!(prompt_tool("Claude is waiting for your input"), None);
        assert!(tool_named("Bash", "Bash"));
        assert!(!tool_named("Bash", "Write"));
        assert!(tool_named(
            "linear - get_issue (MCP)",
            "mcp__linear__get_issue"
        ));
        assert!(!tool_named("Bash", "mcp__linear__get_issue"));
    }

    #[test]
    fn unknown_folders_are_reported_then_attached() {
        let mut e = engine();
        let mut raw = event(SESSION_START, json!({})).raw;
        raw["cwd"] = json!("/elsewhere/x");
        let outcome = e.handle(&HookEvent::parse(raw).unwrap(), None, 1).unwrap();
        assert!(outcome.unknown_folder);
        e.store()
            .upsert_candidates(
                &[Candidate {
                    key: PathBuf::from("/elsewhere/x"),
                    name: "x".into(),
                    folders: vec![PathBuf::from("/elsewhere/x")],
                    ..Candidate::default()
                }],
                2,
            )
            .unwrap();
        e.reload_workspaces().unwrap();
        assert_eq!(
            e.store().session("s1").unwrap().unwrap().workspace_id,
            Some(2)
        );
    }

    #[test]
    fn a_one_off_session_still_asks_and_a_folder_rule_takes_the_next_ones() {
        let mut e = engine();
        e.set_home(PathBuf::from("/home/u"));
        let mut start = event(SESSION_START, json!({})).raw;
        start["cwd"] = json!("/tmp/essai");
        e.handle(&HookEvent::parse(start.clone()).unwrap(), None, 1)
            .unwrap();
        crate::one_off::mark(e.store(), "s1", true, e.home()).unwrap();
        let mut ask = event(PERMISSION_REQUEST, bash("rm -rf build")).raw;
        ask["cwd"] = json!("/tmp/essai");
        let asked = e
            .handle(&HookEvent::parse(ask).unwrap(), None, 1_000)
            .unwrap();
        assert!(asked.wait_for.is_some(), "the hook waits for a click");
        let snapshot = e.snapshot(5_000).unwrap();
        assert!(snapshot.one_off.contains("s1"));
        assert_eq!(snapshot.pending.len(), 1, "its request reaches the notch");
        assert_eq!(snapshot.pending[0].session_id, "s1");

        // « Toujours ponctuel dans ce dossier »: a new session there is one-off at once.
        crate::one_off::keep_folder_of(e.store(), "s1").unwrap();
        start["session_id"] = json!("s2");
        e.handle(&HookEvent::parse(start).unwrap(), None, 6_000)
            .unwrap();
        let snapshot = e.snapshot(7_000).unwrap();
        assert_eq!(
            snapshot.one_off,
            ["s1".to_string(), "s2".to_string()].into()
        );
        // The scratch folder too, under the home folder.
        let mut scratch = event(SESSION_START, json!({})).raw;
        scratch["session_id"] = json!("s3");
        scratch["cwd"] = json!("/home/u/Mirador");
        e.handle(&HookEvent::parse(scratch).unwrap(), None, 8_000)
            .unwrap();
        assert!(e.snapshot(9_000).unwrap().one_off.contains("s3"));
        // A session of a workspace is never one-off.
        e.handle(
            &event(SESSION_START, json!({"session_id": "s4"})),
            None,
            9_000,
        )
        .unwrap();
        assert!(!e.snapshot(9_500).unwrap().one_off.contains("s4"));
    }

    #[test]
    fn a_request_shows_only_once_it_has_waited() {
        let mut e = engine();
        let asked = e
            .handle(
                &event(PERMISSION_REQUEST, bash("npm run migrate")),
                None,
                1_000,
            )
            .unwrap();
        assert_eq!(asked.reveal_in, Some(REVEAL_DELAY_MS));
        let shown = |e: &Engine, now| e.snapshot(now).unwrap().pending.len();
        let session_state = |e: &Engine, now| e.snapshot(now).unwrap().sessions[0].state;
        assert_eq!(shown(&e, 1_500), 0);
        // Meanwhile the session looks busy, not waiting.
        assert_eq!(session_state(&e, 1_500), SessionState::Running);
        assert_eq!(shown(&e, 2_000), 1);
        assert_eq!(session_state(&e, 2_000), SessionState::Waiting);

        // Auto mode: a call Claude Code settles itself within the delay never shows.
        let mut raw = event(PERMISSION_REQUEST, bash("ls -la")).raw;
        raw["permission_mode"] = json!("auto");
        let auto = e
            .handle(&HookEvent::parse(raw).unwrap(), None, 10_000)
            .unwrap();
        assert_eq!(auto.reveal_in, Some(REVEAL_DELAY_AUTO_MS));
        assert_eq!(shown(&e, 12_000), 1);
        let done = e
            .handle(
                &event(
                    POST_TOOL_USE,
                    json!({"tool_name": "Bash", "tool_input": {"command": "ls -la"}}),
                ),
                None,
                12_500,
            )
            .unwrap();
        assert_eq!(done.settled, vec![auto.wait_for.unwrap()]);
        assert_eq!(shown(&e, 13_500), 1);
    }

    #[test]
    fn hiding_a_workspace_hands_its_sessions_to_the_one_around_it() {
        let mut e = engine();
        let folder = |key: &str, name: &str| Candidate {
            key: PathBuf::from(key),
            name: name.into(),
            folders: vec![PathBuf::from(key)],
            ..Candidate::default()
        };
        e.store()
            .upsert_candidates(
                &[
                    folder("/code/commissions", "Commissions"),
                    folder("/code/commissions/frontend", "frontend"),
                ],
                1,
            )
            .unwrap();
        e.reload_workspaces().unwrap();
        let id_of = |e: &Engine, name: &str| {
            e.store()
                .workspaces()
                .unwrap()
                .into_iter()
                .find(|w| w.name == name)
                .unwrap()
                .id
        };
        let (commissions, frontend) = (id_of(&e, "Commissions"), id_of(&e, "frontend"));
        let mut raw = event(SESSION_START, json!({})).raw;
        raw["cwd"] = json!("/code/commissions/frontend/src");
        e.handle(&HookEvent::parse(raw).unwrap(), None, 2).unwrap();
        let attached = |e: &Engine| e.store().session("s1").unwrap().unwrap().workspace_id;
        assert_eq!(attached(&e), Some(frontend));

        e.store()
            .set_workspace_status(frontend, WorkspaceStatus::Ignored)
            .unwrap();
        e.reload_workspaces().unwrap();
        assert_eq!(attached(&e), Some(commissions));

        e.store()
            .set_workspace_status(frontend, WorkspaceStatus::Validated)
            .unwrap();
        e.reload_workspaces().unwrap();
        assert_eq!(attached(&e), Some(frontend));
    }

    #[test]
    fn describes_requests() {
        assert_eq!(
            describe(
                Some("Write"),
                &json!({"file_path": "/a/b.rs", "content": "x"})
            ),
            "/a/b.rs"
        );
        assert_eq!(
            describe(Some("mcp__linear__get_issue"), &json!({"id": "ELO-1"})),
            r#"{"id":"ELO-1"}"#
        );
    }

    // « En cours » sections of a STATUS.md, each to the session that writes it (`task_owners`).

    struct StatusRepo {
        _dir: tempfile::TempDir,
        folder: PathBuf,
        engine: Engine,
    }

    impl StatusRepo {
        fn new(text: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let folder = dir.path().join("app");
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("STATUS.md"), text).unwrap();
            let store = Store::open_in_memory().unwrap();
            store
                .upsert_candidates(
                    &[Candidate {
                        key: folder.clone(),
                        name: "app".into(),
                        folders: vec![folder.clone()],
                        ..Candidate::default()
                    }],
                    0,
                )
                .unwrap();
            Self {
                _dir: dir,
                folder,
                engine: Engine::new(store).unwrap(),
            }
        }

        fn file(&self) -> PathBuf {
            self.folder.join("STATUS.md")
        }

        fn text(&self) -> String {
            std::fs::read_to_string(self.file()).unwrap()
        }

        /// What Claude Code does: writes the file, then tells the hook. `tells_before`: with the
        /// file before in `tool_response.originalFile`.
        fn tool(
            &mut self,
            session: &str,
            tool: &str,
            input: Value,
            after: &str,
            tells_before: bool,
            at: i64,
        ) {
            let before = self.text();
            std::fs::write(self.file(), after).unwrap();
            let mut input = input;
            input["file_path"] = json!(self.file().to_string_lossy());
            let mut raw = json!({
                "session_id": session, "cwd": self.folder.join("src").to_string_lossy(),
                "hook_event_name": "PostToolUse", "tool_name": tool, "tool_input": input,
                "tool_response": {"filePath": self.file().to_string_lossy(), "success": true}
            });
            if tells_before {
                raw["tool_response"]["originalFile"] = json!(before);
            }
            self.engine
                .handle(&HookEvent::parse(raw).unwrap(), None, at)
                .unwrap();
        }

        fn edit(&mut self, session: &str, old: &str, new: &str, tells_before: bool, at: i64) {
            let after = self.text().replacen(old, new, 1);
            let input = json!({"old_string": old, "new_string": new});
            self.tool(session, "Edit", input, &after, tells_before, at);
        }

        fn write(&mut self, session: &str, content: &str, tells_before: bool, at: i64) {
            let input = json!({"content": content});
            self.tool(session, "Write", input, content, tells_before, at);
        }

        /// (title, session) of each section known to be written by one, and when.
        fn owners(&self) -> Vec<(String, String, i64)> {
            let snapshot = self.engine.snapshot(0).unwrap();
            snapshot
                .task_owners
                .iter()
                .inspect(|o| assert_eq!(o.file, self.file()))
                .map(|o| (o.title.clone(), o.session_id.clone(), o.updated_at))
                .collect()
        }

        fn owner(&self, title: &str) -> Option<String> {
            self.owners()
                .into_iter()
                .find(|(t, _, _)| t == title)
                .map(|(_, session, _)| session)
        }
    }

    const STATUS_REST: &str = "# État du projet\n## Fait récemment\n- Icône en couches.\n";

    #[test]
    fn two_sessions_write_their_own_section_of_the_same_file() {
        let mut repo = StatusRepo::new(STATUS_REST);
        // Session a writes its steps first, without Claude Code telling the file before.
        repo.edit(
            "a",
            "## Fait récemment",
            "## En cours : Renommer les sessions\n- [ ] Cœur\n- [ ] Chat\n## Fait récemment",
            false,
            10,
        );
        // Session b adds its own under it, the file before told.
        repo.edit(
            "b",
            "- [ ] Chat\n",
            "- [ ] Chat\n## En cours : Jauge d'avancement\n- [ ] Parseur\n- [ ] FFI\n",
            true,
            20,
        );
        assert_eq!(repo.owner("Renommer les sessions").as_deref(), Some("a"));
        assert_eq!(repo.owner("Jauge d'avancement").as_deref(), Some("b"));
        // The sessions exist, the hook made them.
        assert!(repo.engine.store().session("b").unwrap().is_some());
    }

    #[test]
    fn a_session_ticks_a_box_of_its_own_section() {
        let mut repo = StatusRepo::new(&format!(
            "## En cours : Tâche A\n- [ ] a1\n- [ ] a2\n## En cours : Tâche B\n- [ ] b1\n{STATUS_REST}"
        ));
        repo.edit(
            "a",
            "## En cours : Tâche A\n- [ ] a1",
            "## En cours : Tâche A\n- [x] a1",
            false,
            10,
        );
        repo.edit("b", "- [ ] b1", "- [x] b1", false, 20);
        assert_eq!(repo.owner("Tâche A").as_deref(), Some("a"));
        assert_eq!(repo.owner("Tâche B").as_deref(), Some("b"));
        // a ticks its second box: its section only, at the new date.
        repo.edit("a", "- [ ] a2", "- [x] a2", true, 30);
        let owners = repo.owners();
        assert!(owners.contains(&("Tâche A".into(), "a".into(), 30)));
        assert!(owners.contains(&("Tâche B".into(), "b".into(), 20)));
    }

    #[test]
    fn a_section_taken_out_forgets_its_session() {
        let a = "## En cours : Tâche A\n- [x] a1\n";
        let b = "## En cours : Tâche B\n- [ ] b1\n";
        let mut repo = StatusRepo::new(&format!("{a}{b}{STATUS_REST}"));
        repo.edit("a", "- [x] a1", "- [ ] a1", false, 5);
        repo.edit("b", "- [ ] b1", "- [x] b1", false, 6);
        assert_eq!(repo.owners().len(), 2);
        // a's task is done: its section goes, « Fait récemment » gets a line.
        repo.edit("a", "## En cours : Tâche A\n- [ ] a1\n", "", false, 10);
        repo.edit(
            "a",
            "- Icône en couches.",
            "- Icône en couches.\n- Tâche A.",
            false,
            11,
        );
        assert_eq!(repo.owner("Tâche A"), None);
        assert_eq!(repo.owner("Tâche B").as_deref(), Some("b"));
        // Taken out by hand (no hook): forgotten at the next write of the file.
        let text = repo.text().replace("## En cours : Tâche B\n- [x] b1\n", "");
        assert_ne!(text, repo.text());
        std::fs::write(repo.file(), &text).unwrap();
        repo.edit("a", "- Tâche A.", "- Tâche A, vérifiée.", false, 12);
        assert!(repo.owners().is_empty());
    }

    #[test]
    fn a_write_of_the_whole_file_takes_only_what_it_changed() {
        let a = "## En cours : Tâche A\n- [x] a1\n- [ ] a2\n";
        let mut repo = StatusRepo::new(&format!("{a}{STATUS_REST}"));
        repo.edit("a", "- [x] a1", "- [x] a1", false, 1);
        repo.edit("a", "- [ ] a2", "- [ ] a2", false, 2);
        // The edits changed nothing: no owner yet. a ticks for real.
        assert_eq!(repo.owner("Tâche A"), None);
        repo.edit("a", "- [ ] a2", "- [x] a2", false, 3);
        assert_eq!(repo.owner("Tâche A").as_deref(), Some("a"));
        let a_done = "## En cours : Tâche A\n- [x] a1\n- [x] a2\n";

        // b rewrites the whole file with its section added, Claude Code telling the file before:
        // only its section changed.
        let b = "## En cours : Tâche B\n- [ ] b1\n";
        repo.write("b", &format!("{a_done}{b}{STATUS_REST}"), true, 10);
        assert_eq!(repo.owner("Tâche A").as_deref(), Some("a"));
        assert_eq!(repo.owner("Tâche B").as_deref(), Some("b"));

        // c rewrites it again, without the file before, with a section of its own: it never
        // takes a section another session writes.
        let c = "## En cours : Tâche C\n- [ ] c1\n";
        repo.write("c", &format!("{a_done}{b}{c}{STATUS_REST}"), false, 20);
        assert_eq!(repo.owner("Tâche A").as_deref(), Some("a"));
        assert_eq!(repo.owner("Tâche B").as_deref(), Some("b"));
        assert_eq!(repo.owner("Tâche C").as_deref(), Some("c"));

        // b rewrites it with its box ticked and a's section gone: b's section, a's forgotten.
        repo.write(
            "b",
            &format!("## En cours : Tâche B\n- [x] b1\n{c}{STATUS_REST}"),
            true,
            30,
        );
        assert_eq!(repo.owner("Tâche A"), None);
        assert!(repo.owners().contains(&("Tâche B".into(), "b".into(), 30)));
        assert_eq!(repo.owner("Tâche C").as_deref(), Some("c"));
    }

    #[test]
    fn a_section_nobody_writes_has_no_session() {
        // Written before Mirador, or with `sed`: no hook tells of it.
        let mut repo = StatusRepo::new(&format!(
            "## En cours : Écrite à la main\n- [ ] Une étape\n{STATUS_REST}"
        ));
        let bash = json!({"tool_name": "Bash", "tool_input": {"command": "sed -i '' 's/\\[ \\]/[x]/' STATUS.md"},
            "tool_response": {"stdout": ""}});
        let mut raw = bash;
        raw["session_id"] = json!("a");
        raw["cwd"] = json!(repo.folder.to_string_lossy());
        raw["hook_event_name"] = json!("PostToolUse");
        std::fs::write(repo.file(), repo.text().replace("[ ]", "[x]")).unwrap();
        repo.engine
            .handle(&HookEvent::parse(raw).unwrap(), None, 10)
            .unwrap();
        assert!(repo.owners().is_empty());
        // An edit elsewhere in the file leaves it without a session too.
        repo.edit(
            "a",
            "- Icône en couches.",
            "- Icône en couches, vérifiée.",
            false,
            11,
        );
        assert!(repo.owners().is_empty());
        // A STATUS.md outside the workspace's folders is not read.
        let other = repo._dir.path().join("ailleurs");
        std::fs::create_dir(&other).unwrap();
        let raw = json!({"session_id": "a", "cwd": other.to_string_lossy(),
            "hook_event_name": "PostToolUse", "tool_name": "Write",
            "tool_input": {"file_path": other.join("STATUS.md").to_string_lossy(),
                "content": "## En cours : Ailleurs\n- [ ] x\n"}});
        std::fs::write(other.join("STATUS.md"), "## En cours : Ailleurs\n- [ ] x\n").unwrap();
        repo.engine
            .handle(&HookEvent::parse(raw).unwrap(), None, 12)
            .unwrap();
        assert!(repo.owners().is_empty());
    }
}
