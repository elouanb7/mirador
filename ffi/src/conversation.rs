//! The chat (⌘K) and the plan's usage, as Swift sees them. The work is in
//! `mirador_core::conversation`, `mirador_core::transcript` and `mirador_core::usage`; this file
//! only crosses the bridge.

use super::chat_tools::PermissionModeKind;
use super::{CoreError, MiradorCore, SessionState, failed, state};
use mirador_core::{conversation, integration, paths, tr, usage};

/// A conversation in the chat's list.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConversationView {
    pub session_id: String,
    /// The workspace of the session; `None` when no workspace shown covers it.
    pub workspace_id: Option<i64>,
    /// The workspace's name, « Ponctuelle » or « Non classé ».
    pub workspace_name: String,
    /// No workspace covers it and the user set it apart from « Non classé » (« Ponctuelle »).
    #[uniffi(default = false)]
    pub one_off: bool,
    /// The name Claude Code shows (given by the user, else Claude's), else the first prompt,
    /// shortened, or « Session sans titre ».
    pub title: String,
    pub state: SessionState,
    /// « En cours », « En attente », « À relire », « Au repos », « Erreur ».
    pub state_label: String,
    /// The last prompt or answer, one line.
    pub last_message: Option<String>,
    pub last_activity_at: i64,
    /// The user's last message (the session's start before the first one known): the list's
    /// order, and the time it shows.
    #[uniffi(default = 0)]
    pub last_prompt_at: i64,
    pub in_editor: bool,
    /// Where it runs, `~/…` under the home folder.
    pub folder: String,
    /// Its workspace's callsign (« COO·TOURNÉES »), or its folder's for « Non classé ».
    #[uniffi(default = "")]
    pub callsign: String,
    /// It runs in Mirador now (« Sessions sans éditeur ») : the chat is its window, the
    /// composer writes into its terminal.
    #[uniffi(default = false)]
    pub hosted: bool,
    /// Mirador started it, running or stopped since (Mirador quit, « Arrêter »): « Reprendre
    /// dans Cursor » continues it in the editor.
    #[uniffi(default = false)]
    pub launched_in_mirador: bool,
    /// Pinned in Mirador: listed first, under « Épinglées ».
    #[uniffi(default = false)]
    pub pinned: bool,
    /// An answer of it is bookmarked, in Mirador or in Claude Code.
    #[uniffi(default = false)]
    pub bookmarked: bool,
    /// The tool it is held with, for the small label naming it: « Codex »; `None` for Claude
    /// Code.
    #[uniffi(default = None)]
    pub agent_label: Option<String>,
    /// Mirador only shows it: no message, no name goes back to its tool.
    #[uniffi(default = false)]
    pub read_only: bool,
    /// How freely it works, as Claude Code last told; `None` until it does.
    #[uniffi(default = None)]
    pub mode: Option<PermissionModeKind>,
    /// « Accès complet », « Auto »; empty without a mode.
    #[uniffi(default = "")]
    pub mode_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChatRole {
    User,
    Assistant,
    /// A tool Claude called, in one short line.
    Tool,
}

/// A conversation a search found.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConversationMatch {
    pub conversation: ConversationView,
    /// The latest message holding the words, around them; `None` when only the title or the
    /// project matches.
    pub excerpt: Option<String>,
    /// How many messages hold the words.
    pub messages: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChatMessageView {
    /// Stable from one read to the next.
    pub id: String,
    pub role: ChatRole,
    /// Markdown for `User` and `Assistant`; for `Tool` a short line: « Bash · npm test »,
    /// « Lecture · src/main.rs », « Modification · src/lib.rs ».
    pub text: String,
    /// For `Tool`: the whole command, or the full path.
    pub detail: Option<String>,
    /// Milliseconds; 0 when the transcript does not tell.
    pub at: i64,
    /// For `Tool`: what it printed or sent back (its first lines); `None` until its result is
    /// written.
    #[uniffi(default = None)]
    pub output: Option<String>,
    #[uniffi(default = false)]
    pub output_is_error: bool,
    /// For an edit: its lines, removed, added and around.
    #[uniffi(default = [])]
    pub diff: Vec<DiffLineView>,
    /// Lines added and removed by an edit.
    #[uniffi(default = 0)]
    pub added: u32,
    #[uniffi(default = 0)]
    pub removed: u32,
    /// For `Tool`: its name as Claude Code shows it (`Read`, `Bash`, `get_issue (linear)`).
    #[uniffi(default = None)]
    pub tool_name: Option<String>,
    /// For `Tool`: what it worked on, short (`src/main.rs`, `npm test`).
    #[uniffi(default = None)]
    pub tool_target: Option<String>,
    /// For a command: what it does, in Claude's words (« Run the unit tests »).
    #[uniffi(default = None)]
    pub tool_description: Option<String>,
    /// For `Tool` with its result: « 182 lignes » for a read, « code 0 » for a command.
    #[uniffi(default = None)]
    pub tool_meta: Option<String>,
    /// For `User`: the images joined to the message (pasted in the editor, or joined from
    /// Mirador with `@`).
    #[uniffi(default = [])]
    pub images: Vec<ChatImageView>,
    /// For `User`: the other files joined to the message, whose mentions left its text.
    #[uniffi(default = [])]
    pub files: Vec<ChatFileView>,
}

/// A file the user joined to a message, other than an image.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatFileView {
    /// Absolute path; the file may be gone since.
    pub path: String,
    /// « contrat.pdf ».
    pub name: String,
}

/// An image the user joined to a message.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatImageView {
    /// Absolute path of the file.
    pub path: String,
    /// « image.png », or the joined file's name.
    pub name: String,
    /// « 735×112 »; `None` when the file does not tell.
    pub size_label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum DiffKind {
    Added,
    Removed,
    Context,
    /// A hunk's header (`@@ -12,4 +12,6 @@`) or « … N lignes de plus ».
    Hunk,
}

/// One line of an edit, without its `+`, `-` or ` `.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct DiffLineView {
    pub kind: DiffKind,
    pub text: String,
    /// Its line number: in the new file, in the old one for a removed line; `None` when the
    /// edit does not tell.
    #[uniffi(default = None)]
    pub number: Option<u64>,
    /// Where it is in the new file, a removed line included: the editor opens there.
    #[uniffi(default = None)]
    pub position: Option<u64>,
}

/// One usage window of the plan.
#[derive(Debug, Clone, uniffi::Record)]
pub struct UsageWindowView {
    /// « 5 heures », « Semaine ».
    pub name: String,
    /// 0 to 100.
    pub used_percent: Option<f64>,
    /// When the window resets, in milliseconds.
    pub resets_at: Option<i64>,
    /// « 42 % · reprise à 16:00 », « 18 % · reprise jeudi 09:00 » (local time).
    pub detail: String,
    /// « 42 % ».
    #[uniffi(default = None)]
    pub percent_label: Option<String>,
    /// « Reprise à 16:00 », « Reprise jeudi 09:00 ».
    #[uniffi(default = None)]
    pub reset_label: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct UsageView {
    pub windows: Vec<UsageWindowView>,
    /// When Claude Code last handed the limits to the status line, in milliseconds.
    pub updated_at: i64,
    /// The plan's usage page on claude.ai, opened by a click on the usage.
    #[uniffi(default = "https://claude.ai/settings/usage")]
    pub page_url: String,
}

#[uniffi::export]
impl MiradorCore {
    /// The sessions of the last 7 days, most recent first: those the hooks reported and those
    /// only seen in their transcript.
    pub fn conversations(&self) -> Result<Vec<ConversationView>, CoreError> {
        let history = self.handle.hosted_history();
        let hosted = self.handle.hosted();
        Ok(self
            .handle
            .conversations()
            .map_err(failed)?
            .into_iter()
            .map(|c| {
                let mut view = conversation_view(c);
                view.hosted = hosted.is_running(&view.session_id);
                view.launched_in_mirador = view.hosted || history.contains(&view.session_id);
                view
            })
            .collect())
    }

    /// One conversation, whatever its age: a tab kept open, a bookmark's; `None` when Mirador
    /// does not know the session. Reads the store: call it off the main thread.
    pub fn conversation(&self, session_id: String) -> Result<Option<ConversationView>, CoreError> {
        Ok(self
            .handle
            .conversation(&session_id)
            .map_err(failed)?
            .map(|c| {
                let mut view = conversation_view(c);
                view.hosted = self.handle.hosted().is_running(&view.session_id);
                view.launched_in_mirador =
                    view.hosted || self.handle.hosted_history().contains(&view.session_id);
                view
            }))
    }

    /// « Rechercher une conversation » : the conversations matching `query` by their title or
    /// their project, then by their messages; older than the list's 7 days too. Reads the
    /// transcripts (about a second the first time): call it off the main thread.
    pub fn search_conversations(&self, query: String) -> Result<Vec<ConversationMatch>, CoreError> {
        let history = self.handle.hosted_history();
        let hosted = self.handle.hosted();
        Ok(self
            .handle
            .search_conversations(&query)
            .map_err(failed)?
            .into_iter()
            .map(|found| {
                let mut view = conversation_view(found.conversation);
                view.hosted = hosted.is_running(&view.session_id);
                view.launched_in_mirador = view.hosted || history.contains(&view.session_id);
                ConversationMatch {
                    conversation: view,
                    excerpt: found.excerpt,
                    messages: found.messages,
                }
            })
            .collect())
    }

    /// The last `limit` messages of a session, oldest first, read from its transcript (only
    /// what was appended since the last call is decoded). Reads files: call it off the main
    /// thread.
    pub fn conversation_messages(
        &self,
        session_id: String,
        limit: u32,
    ) -> Result<Vec<ChatMessageView>, CoreError> {
        Ok(self
            .handle
            .conversation_messages(&session_id, limit as usize)
            .map_err(failed)?
            .into_iter()
            .map(chat_message_view)
            .collect())
    }

    /// For the chat while `usage()` is `None`: why there is no usage, and what to do
    /// (`hook_path`: as for `claude_integration`).
    pub fn usage_missing_label(&self, hook_path: String) -> String {
        let asks_claude_code = self
            .handle
            .app_settings()
            .is_ok_and(|settings| settings.usage_from_claude_code);
        if asks_claude_code {
            return match self.handle.usage_probe_error() {
                Some(error) => tr!("Quotas non relevés. {0}", error),
                None => tr!("Quotas en cours de relevé auprès de Claude Code…").to_string(),
            };
        }
        let path = paths::claude_user_settings();
        let command = self.hook_command(&hook_path);
        match integration::read_status(&path, &command) {
            Ok(status) => status.usage_missing_label().to_string(),
            Err(_) => {
                tr!("Quotas non relevés : les réglages de Claude Code sont illisibles.").to_string()
            }
        }
    }

    /// « Opus 5.5 · effort très élevé »: the model and the effort of the session's latest
    /// answer, read from its transcript; `None` when it does not tell. Reads files: call it off
    /// the main thread.
    pub fn conversation_model(&self, session_id: String) -> Option<String> {
        self.handle.conversation_model(&session_id).ok().flatten()
    }

    /// The tokens of a conversation, whatever its age; `None` when Claude has not answered in it.
    /// May read its transcript: call it off the main thread.
    pub fn conversation_tokens(&self, session_id: String) -> Option<super::SessionTokensView> {
        self.handle
            .tokens_of(&session_id)
            .filter(|t| t.used.answers > 0)
            .map(|t| super::tokens_view(&t, self.handle.session_account(&session_id).as_ref()))
    }

    /// The plan's usage limits, as the status line last received them; `None` when none
    /// arrived yet (API key, not connected, editor sessions only) or every window has reset.
    pub fn usage(&self) -> Option<UsageView> {
        self.handle.usage().map(usage_view)
    }

    /// Where the plan's usage comes from, one sentence for Réglages › Outils d'IA: « Usage du
    /// forfait : relevé par la ligne d'état. » (`hook_path`: as for `claude_integration`).
    pub fn claude_usage_label(&self, hook_path: String) -> String {
        let asks_claude_code = self
            .handle
            .app_settings()
            .is_ok_and(|settings| settings.usage_from_claude_code);
        if asks_claude_code {
            let source = tr!(
                "Usage du forfait : demandé à Claude Code toutes les 2 min pendant le travail, toutes les 20 min sinon."
            );
            return match self.handle.usage_probe_error() {
                Some(error) => tr!("{0} Dernière demande sans réponse : {1}", source, error),
                None => source.to_string(),
            };
        }
        let path = paths::claude_user_settings();
        let command = self.hook_command(&hook_path);
        match integration::read_status(&path, &command) {
            Ok(status) => status.usage_label().to_string(),
            Err(_) => tr!("Usage du forfait : non relevé.").to_string(),
        }
    }
}

fn conversation_view(c: conversation::Conversation) -> ConversationView {
    ConversationView {
        session_id: c.session_id,
        workspace_id: c.workspace_id,
        workspace_name: c.workspace_name,
        one_off: c.one_off,
        title: c.title,
        state: state(c.state),
        state_label: c.state_label,
        last_message: c.last_message,
        last_activity_at: c.last_activity_at,
        last_prompt_at: c.last_prompt_at,
        in_editor: c.in_editor,
        folder: c.folder,
        callsign: c.callsign,
        hosted: false,
        launched_in_mirador: false,
        pinned: c.pinned,
        bookmarked: c.bookmarked,
        agent_label: super::agent_label(c.agent),
        read_only: c.agent.is_read_only(),
        mode: c.mode.map(Into::into),
        mode_label: super::mode_label(c.mode),
    }
}

pub(super) fn chat_message_view(m: conversation::ChatMessage) -> ChatMessageView {
    ChatMessageView {
        id: m.id,
        role: match m.role {
            conversation::ChatRole::User => ChatRole::User,
            conversation::ChatRole::Assistant => ChatRole::Assistant,
            conversation::ChatRole::Tool => ChatRole::Tool,
        },
        text: m.text,
        detail: m.detail,
        at: m.at,
        output: m.output,
        output_is_error: m.output_error,
        diff: diff_line_views(&m.diff),
        added: m.added,
        removed: m.removed,
        tool_name: m.tool_name,
        tool_target: m.tool_target,
        tool_description: m.tool_description,
        tool_meta: m.tool_meta,
        images: m
            .images
            .into_iter()
            .map(|i| ChatImageView {
                size_label: i.size_label(),
                path: i.path,
                name: i.name,
            })
            .collect(),
        files: m
            .files
            .into_iter()
            .map(|f| ChatFileView {
                path: f.path,
                name: f.name,
            })
            .collect(),
    }
}

pub(super) fn diff_line_views(lines: &[String]) -> Vec<DiffLineView> {
    lines
        .iter()
        .zip(conversation::diff_numbers(lines))
        .zip(conversation::diff_positions(lines))
        .map(|((line, number), position)| diff_line_view(line, number, position))
        .collect()
}

fn diff_line_view(line: &str, number: Option<u64>, position: Option<u64>) -> DiffLineView {
    let (kind, text) = match line.chars().next() {
        Some('+') => (DiffKind::Added, &line[1..]),
        Some('-') => (DiffKind::Removed, &line[1..]),
        Some(' ') => (DiffKind::Context, &line[1..]),
        _ => (DiffKind::Hunk, line),
    };
    DiffLineView {
        kind,
        text: text.to_string(),
        number,
        position,
    }
}

fn usage_view(u: usage::Usage) -> UsageView {
    UsageView {
        windows: u
            .windows
            .into_iter()
            .map(|w| UsageWindowView {
                name: w.name,
                used_percent: w.used_percent,
                resets_at: w.resets_at,
                detail: w.detail,
                percent_label: w.percent_label,
                reset_label: w.reset_label,
            })
            .collect(),
        updated_at: u.updated_at,
        page_url: usage::USAGE_PAGE_URL.to_string(),
    }
}
