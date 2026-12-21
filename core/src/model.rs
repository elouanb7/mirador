//! Domain types shared by the store, the engine, the server and the interfaces.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// A closed set of values stored as text in SQLite and sent as text on the wire.
macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $($(#[$vmeta])* #[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub fn parse(text: &str) -> Option<Self> {
                match text { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

string_enum!(
    /// Where a session stands, as the interface shows it.
    SessionState {
        Running => "running",
        Waiting => "waiting",
        Review => "review",
        Idle => "idle",
        Error => "error",
    }
);

impl SessionState {
    /// The two words the charter uses for this state.
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => tr!("En cours"),
            Self::Waiting => tr!("En attente"),
            Self::Review => tr!("À relire"),
            Self::Idle => tr!("Au repos"),
            Self::Error => tr!("Erreur"),
        }
    }
}

string_enum!(
    /// What Claude is waiting for.
    RequestKind {
        Permission => "permission",
        Question => "question",
        /// Claude Code says it waits for something Mirador cannot answer (no hook holds it).
        Notice => "notice",
    }
);

string_enum!(
    RequestStatus {
        Pending => "pending",
        /// Mirador sent a decision to the hook.
        Answered => "answered",
        /// The user handed it back to the editor ("Ouvrir dans Cursor").
        Released => "released",
        /// Answered in the editor while the hook was waiting.
        ResolvedElsewhere => "resolved_elsewhere",
        /// The hook went away (Claude Code timeout, session closed) without a decision.
        Expired => "expired",
    }
);

string_enum!(
    /// Where the user answered.
    Channel {
        Notch => "notch",
        Window => "window",
        Cli => "cli",
        Editor => "editor",
    }
);

string_enum!(
    WorkspaceStatus {
        /// Found by detection, not confirmed yet.
        Suggested => "suggested",
        Validated => "validated",
        Ignored => "ignored",
    }
);

string_enum!(
    /// Who told Mirador about a session.
    SessionSource {
        /// Claude Code's hooks: they decide its state and its requests.
        Hook => "hook",
        /// Only its transcript was read (no hook reported it yet).
        Transcript => "transcript",
    }
);

string_enum!(
    /// The AI tool a session belongs to. What is proper to a tool stays in its modules: Claude
    /// Code's in `transcript`, `hook_event`, `hosted`…, Codex's in `codex`.
    AgentKind {
        ClaudeCode => "claude_code",
        Codex => "codex",
    }
);

/// The sessions kept before Mirador knew other tools are Claude Code's.
impl Default for AgentKind {
    fn default() -> Self {
        Self::ClaudeCode
    }
}

impl AgentKind {
    /// The tool's name, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    /// How the tool is named in a conversation, where « Claude » answers.
    pub fn speaker(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude",
            Self::Codex => "Codex",
        }
    }

    /// Mirador only reads its sessions: no message, no name, no answer goes back to it. Every
    /// action that writes to a session or resumes it asks this first.
    pub fn is_read_only(self) -> bool {
        match self {
            Self::ClaudeCode => false,
            Self::Codex => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: i64,
    /// Main path: the `.code-workspace` file, else the folder.
    pub key: String,
    pub name: String,
    pub client: Option<String>,
    pub folders: Vec<PathBuf>,
    pub code_workspace: Option<PathBuf>,
    pub keywords: Vec<String>,
    pub description: Option<String>,
    pub linear_team: Option<String>,
    pub linear_label: Option<String>,
    pub last_opened_at: Option<i64>,
    pub status: WorkspaceStatus,
    pub sources: Vec<String>,
    /// Kept first in the sidebar and the overview.
    pub pinned: bool,
    /// The user's categories (« Freelance », « Perso »), to filter the lists.
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Workspace {
    /// What the editor opens: the `.code-workspace` file, else the first folder, else the key.
    pub fn open_target(&self) -> PathBuf {
        self.code_workspace
            .clone()
            .or_else(|| self.folders.first().cloned())
            .unwrap_or_else(|| PathBuf::from(&self.key))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub session_id: String,
    pub workspace_id: Option<i64>,
    pub title: Option<String>,
    pub state: SessionState,
    pub cwd: PathBuf,
    pub transcript_path: Option<PathBuf>,
    /// `claude-vscode` for the editor extension, `cli` for the terminal, when known.
    pub entrypoint: Option<String>,
    pub started_at: i64,
    pub last_activity_at: i64,
    pub summary: Option<String>,
    pub ended_at: Option<i64>,
    /// When the user last sent a message in it (ms). Lists follow it, not Claude's activity,
    /// so they stay put while Claude works.
    #[serde(default)]
    pub last_prompt_at: Option<i64>,
    /// The tool it belongs to.
    #[serde(default)]
    pub agent: AgentKind,
    /// How freely it works, as its last event said; `None` until one does.
    #[serde(default)]
    pub mode: Option<PermissionMode>,
}

string_enum!(
    /// How freely a session works: Claude Code's permission modes, by its own names (in its
    /// hooks and its options). The user picks one when launching (`--permission-mode`), or in
    /// Claude Code; Mirador only shows it afterwards, and never widens it. Whatever the mode, a
    /// request that reaches Mirador waits for a click.
    PermissionMode {
        /// « Supervisé » : each command or change not already allowed is asked.
        Supervised => "default",
        /// Files change without asking, commands ask.
        AcceptEdits => "acceptEdits",
        /// Claude Code plans without changing anything.
        Plan => "plan",
        /// Claude Code judges each action itself, and asks only about those it finds risky.
        Auto => "auto",
        /// What would ask is refused.
        DontAsk => "dontAsk",
        /// « Accès complet » : nothing is asked, but what the user's own rules ask or refuse.
        FullAccess => "bypassPermissions",
    }
);

impl PermissionMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Supervised => tr!("Supervisé"),
            Self::AcceptEdits => tr!("Modifications acceptées"),
            Self::Plan => tr!("Plan"),
            Self::Auto => tr!("Auto"),
            Self::DontAsk => tr!("Refus d’office"),
            Self::FullAccess => tr!("Accès complet"),
        }
    }
}

impl Session {
    /// Where the session goes in a list: the user's last message, else its start.
    pub fn order_at(&self) -> i64 {
        self.last_prompt_at.unwrap_or(self.started_at)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: i64,
    pub session_id: String,
    /// Set when a subagent asks; subagents share their parent's session id.
    pub agent_id: Option<String>,
    pub kind: RequestKind,
    pub tool_name: Option<String>,
    pub tool_input: Value,
    /// `permission_suggestions` from Claude Code: the rules "always allow" can add.
    pub suggestions: Vec<Value>,
    /// One line for the card: the command, the file, the question.
    pub text: String,
    pub received_at: i64,
    pub status: RequestStatus,
    pub answer: Option<Value>,
    pub answered_at: Option<i64>,
    pub channel: Option<Channel>,
    /// A notice for a permission Claude Code shows in the editor (its `permission_prompt`, the
    /// hook already gone): it can only be given there, never from Mirador. `tool_name` and
    /// `tool_input` hold the call when the engine could tell which one (`engine`).
    #[serde(default)]
    pub in_editor: bool,
}

impl Request {
    /// A permission waiting in the editor whose call is known: it belongs to one agent (the
    /// main one or a subagent), and only that agent's next steps tell it was given.
    pub fn is_editor_prompt_of_a_call(&self) -> bool {
        self.kind == RequestKind::Notice && self.in_editor && self.tool_name.is_some()
    }

    /// The same tool call, by the same agent.
    pub fn same_call(&self, other: &Request) -> bool {
        self.agent_id == other.agent_id
            && self.tool_name == other.tool_name
            && self.tool_input == other.tool_input
    }
}

/// A session Mirador runs, stopped on a screen of Claude Code no hook reports (folder trust,
/// first run, a permission asked in the terminal…: `hosted::screen`). It waits in the same queue
/// as the requests; its buttons send a key to the terminal, on the user's click only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerminalDialog {
    /// Unique in this run, the same while the screen stays (`hosted::ShownDialog::id`): what
    /// a click answers.
    pub id: u64,
    pub session_id: String,
    pub kind: crate::hosted::DialogKind,
    /// When it appeared (ms): its place among the requests.
    pub since: i64,
    /// A permission prompt's own lines, as the terminal draws them (the tool, the command);
    /// empty for the other screens.
    #[serde(default)]
    pub prompt: Vec<String>,
}

/// Everything an interface needs to draw itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub workspaces: Vec<Workspace>,
    pub sessions: Vec<Session>,
    pub pending: Vec<Request>,
    /// The blocking screens of the sessions Mirador runs, most recent first: they wait as the
    /// requests do (`hosted::waiting`). Filled by the server.
    #[serde(default)]
    pub terminal_dialogs: Vec<TerminalDialog>,
    /// The sessions without workspace set apart as one-off (« Ponctuelle »), by id: out of
    /// « Non classé » (see `one_off`). Filled by the engine.
    #[serde(default)]
    pub one_off: std::collections::BTreeSet<String>,
    /// The sessions the user pinned in Mirador (`pins`), by id. Filled by the engine.
    #[serde(default)]
    pub pinned: std::collections::BTreeSet<String>,
    /// The sessions with an answer bookmarked in Mirador or in Claude Code (`bookmarks`), by
    /// id. Filled by the server.
    #[serde(default)]
    pub bookmarked: std::collections::BTreeSet<String>,
    /// The « En cours » sections of the `STATUS.md` files known to be written by a session
    /// (`task_owners`). Filled by the engine.
    #[serde(default)]
    pub task_owners: Vec<crate::task_owners::TaskOwner>,
}

/// Where a session is listed: its workspace, « Ponctuelle » or « Non classé ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SessionGroup {
    Workspace(i64),
    /// No workspace shown covers its folder, and the user did not set it apart.
    Unsorted,
    /// No workspace covers it; the user set it apart, or its folder is a one-off one.
    OneOff,
}

impl Snapshot {
    /// The session known to write the section `title` of `file` (`<folder>/STATUS.md`).
    pub fn task_owner(
        &self,
        file: &std::path::Path,
        title: &str,
    ) -> Option<&crate::task_owners::TaskOwner> {
        self.task_owners
            .iter()
            .find(|o| o.file == file && o.title == title)
    }

    /// What waits for the user: the requests and the terminals' screens (the notch's count).
    pub fn waiting_count(&self) -> usize {
        self.pending.len() + self.terminal_dialogs.len()
    }

    /// A request or a terminal's screen of this session waits for the user.
    pub fn waits(&self, session_id: &str) -> bool {
        self.pending.iter().any(|r| r.session_id == session_id)
            || self
                .terminal_dialogs
                .iter()
                .any(|d| d.session_id == session_id)
    }

    /// A workspace shown always wins: a session it covers is never one-off.
    pub fn is_one_off(&self, session: &Session) -> bool {
        self.group(session) == SessionGroup::OneOff
    }

    /// Where `session` is listed.
    pub fn group(&self, session: &Session) -> SessionGroup {
        match self.workspace(session.workspace_id) {
            Some(workspace) => SessionGroup::Workspace(workspace.id),
            None if self.one_off.contains(&session.session_id) => SessionGroup::OneOff,
            None => SessionGroup::Unsorted,
        }
    }

    pub fn workspace(&self, id: Option<i64>) -> Option<&Workspace> {
        id.and_then(|id| self.workspaces.iter().find(|w| w.id == id))
    }

    pub fn session(&self, session_id: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.session_id == session_id)
    }

    /// « Épingler » (`pins`).
    pub fn is_pinned(&self, session_id: &str) -> bool {
        self.pinned.contains(session_id)
    }

    /// An answer of this session is bookmarked, in Mirador or in Claude Code (`bookmarks`).
    pub fn is_bookmarked(&self, session_id: &str) -> bool {
        self.bookmarked.contains(session_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_enums_round_trip() {
        for state in [
            SessionState::Running,
            SessionState::Waiting,
            SessionState::Review,
            SessionState::Idle,
            SessionState::Error,
        ] {
            assert_eq!(SessionState::parse(state.as_str()), Some(state));
            assert_eq!(
                serde_json::to_value(state).unwrap(),
                Value::String(state.as_str().into())
            );
        }
        assert_eq!(
            RequestStatus::parse("resolved_elsewhere"),
            Some(RequestStatus::ResolvedElsewhere)
        );
        assert_eq!(Channel::parse("nope"), None);
    }

    #[test]
    fn a_workspace_opens_its_code_workspace_else_its_first_folder() {
        let mut workspace = Workspace {
            id: 1,
            key: "/code/atelier".into(),
            name: "Atelier".into(),
            client: None,
            folders: vec![
                PathBuf::from("/code/atelier/portail"),
                PathBuf::from("/code/atelier/studio"),
            ],
            code_workspace: Some(PathBuf::from("/code/atelier.code-workspace")),
            keywords: vec![],
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Validated,
            sources: vec![],
            pinned: false,
            tags: Vec::new(),
        };
        assert_eq!(
            workspace.open_target(),
            PathBuf::from("/code/atelier.code-workspace")
        );
        workspace.code_workspace = None;
        assert_eq!(
            workspace.open_target(),
            PathBuf::from("/code/atelier/portail")
        );
        workspace.folders.clear();
        assert_eq!(workspace.open_target(), PathBuf::from("/code/atelier"));
    }
}
