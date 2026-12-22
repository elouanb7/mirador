//! The Ctrl K chat, the context of a request and the pages of a list, as the web interface
//! reads them: the core's views (`mirador-ffi`, `mirador-core`) in JSON, and the commands that
//! read them. Nothing is decided here. A message never goes to a model: a new conversation
//! opens the editor pre-filled (`launch`), and the user sends it from there.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use crate::hook;
use crate::views::{self, SessionState};
use mirador_core::chat_tools::{self, compose, images, launched};
use mirador_core::tr;
use mirador_ffi as ffi;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, State};

// MARK: - Conversations

/// A conversation of the chat's list (a Claude Code session).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationView {
    pub session_id: String,
    pub workspace_id: Option<i64>,
    /// The workspace's name, « Ponctuelle » or « Non classé ».
    pub workspace_name: String,
    /// No workspace covers it and the user set it apart from « Non classé ».
    pub one_off: bool,
    /// The first prompt, shortened, or « Session sans titre ».
    pub title: String,
    pub state: SessionState,
    pub state_label: String,
    /// The last prompt or answer, one line.
    pub last_message: Option<String>,
    pub last_activity_at: i64,
    /// « il y a 5 min »: when the user last wrote in it (the row's time), else its last activity.
    pub time_label: String,
    pub in_editor: bool,
    pub folder: String,
    /// « COO·TOURNÉES », or the folder's for « Non classé ».
    pub callsign: String,
    /// It runs in Mirador now (« Sessions sans éditeur ») : the chat is its window, the composer
    /// writes into its terminal.
    pub hosted: bool,
    /// Mirador started it, running or stopped since: « Reprendre dans Cursor » continues it.
    pub launched_in_mirador: bool,
    /// Pinned in Mirador: listed under « Épinglées ».
    pub pinned: bool,
    /// Claude Code holds at least one bookmarked answer of it.
    pub bookmarked: bool,
}

/// A request launched from the chat, as the chat noted it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchArg {
    pub text: String,
    /// `None` for « Sans workspace ».
    pub workspace_id: Option<i64>,
    /// The scratch folder (`~/…`) of « Sans workspace ».
    #[serde(default)]
    pub folder: Option<String>,
    pub at: i64,
    /// The conversations listed at launch.
    pub known: Vec<String>,
}

/// Where a launched request stands (core `chat_tools::launched`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum LaunchedStatus {
    Waiting,
    Expired,
    Found {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationList {
    /// The core's order: what waits first, then by the user's last message.
    pub items: Vec<ConversationView>,
    /// The launched request's fate, when one was given.
    pub launched: Option<LaunchedStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffKind {
    Added,
    Removed,
    Context,
    Hunk,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLineView {
    pub kind: DiffKind,
    pub text: String,
    pub number: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessageView {
    pub id: String,
    pub role: ChatRole,
    /// Markdown for the user and Claude; one short line for a tool.
    pub text: String,
    pub detail: Option<String>,
    pub at: i64,
    pub output: Option<String>,
    pub output_is_error: bool,
    pub diff: Vec<DiffLineView>,
    pub added: u32,
    pub removed: u32,
    pub tool_name: Option<String>,
    pub tool_target: Option<String>,
    /// What a command does, in Claude's words; `None` for the other tools.
    pub tool_description: Option<String>,
    pub tool_meta: Option<String>,
    /// « 17:52 »; empty when the transcript does not tell.
    pub time: String,
    /// « Aujourd’hui », « Hier », « lundi 7 décembre »: the same words for the messages of a day,
    /// and only for them.
    pub day: String,
    /// For the user: the images joined to the message (pasted in the editor, or joined from
    /// Mirador with `@`, their mentions gone from `text`).
    pub images: Vec<ChatImageView>,
    /// For the user: the other files joined to the message, whose mentions left its text.
    pub files: Vec<ChatFileView>,
}

/// A file joined to a message, other than an image: « contrat.pdf », opened at a click.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatFileView {
    /// Absolute; the file may be gone since.
    pub path: String,
    pub name: String,
}

/// An image of a user's message: « image.png 735×112 », the file at a click.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatImageView {
    /// Absolute: served by `attachment_preview`.
    pub path: String,
    pub name: String,
    /// « 735×112 »; `None` when the file does not tell.
    pub size_label: Option<String>,
}

// MARK: - Liens et fichiers

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    File,
    Image,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkSender {
    User,
    Claude,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatLinkView {
    pub kind: LinkKind,
    pub sender: LinkSender,
    pub name: String,
    pub target: String,
    /// What « Ouvrir » opens; `None` for a search or a pasted image.
    pub open: Option<String>,
    /// « Lu », « Modifié · +42 −9 ».
    pub label: String,
    /// « Moi », « Claude ».
    pub sender_label: String,
    pub at: i64,
    /// « 17:52 ».
    pub time: String,
    pub message_id: String,
    /// How many of the last messages the thread must hold to show its message.
    pub messages_from_end: u64,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationLinksView {
    pub items: Vec<ChatLinkView>,
    pub total: u32,
    pub files: u32,
    pub links: u32,
    pub message_count: u64,
    pub complete: bool,
}

// MARK: - Modifications, recherche

/// A file Claude changed in the conversation, its latest change the one the thread shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFileView {
    /// Relative to the session's folder, else `~/…`.
    pub name: String,
    pub path: String,
    /// « Créé », « Modifié 3 fois ».
    pub label: String,
    pub added: u32,
    pub removed: u32,
    /// « 17:52 ».
    pub time: String,
    pub message_id: String,
    pub messages_from_end: u64,
}

/// « Modifications »: the latest changed first.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationChangesView {
    pub files: Vec<ChangedFileView>,
    /// « +2,8 k », « −217 »; empty when there is none.
    pub added_label: String,
    pub removed_label: String,
}

/// A message holding the words searched, and how many messages the thread must hold for it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationHitView {
    pub message_id: String,
    pub messages_from_end: u64,
}

// MARK: - Composer

/// Where a chat message goes: a session (a follow-up), a workspace (a new session), or the
/// scratch folder of « Sans workspace » (a new one-off session).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TargetArg {
    Session {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    Workspace {
        #[serde(rename = "workspaceId")]
        workspace_id: i64,
    },
    Scratch,
}

impl TargetArg {
    pub(crate) fn ffi(self) -> ffi::ChatTarget {
        match self {
            Self::Session { session_id } => ffi::ChatTarget::Session { session_id },
            Self::Workspace { workspace_id } => ffi::ChatTarget::Workspace { workspace_id },
            Self::Scratch => ffi::ChatTarget::Scratch,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileView {
    /// Relative to the project: what goes after `@`.
    pub path: String,
    pub name: String,
    pub dir: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandSource {
    BuiltIn,
    User,
    Project,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashCommandView {
    pub name: String,
    pub detail: String,
    pub argument_hint: Option<String>,
    pub source: CommandSource,
    pub is_skill: bool,
    /// Why it cannot go from here; `None` when it can.
    pub unavailable: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOptionView {
    pub alias: String,
    pub label: String,
    pub detail: String,
    /// Who pays: goes with the alias in `ChatSessionChoice`; `None` where only the subscription
    /// is offered.
    pub account: Option<String>,
    /// « API · DeepSeek, facturé au token »: the title it goes under, with several accounts.
    pub section: Option<String>,
    /// Paid with a key, by the token.
    pub billed: bool,
}

impl From<ffi::ChatModelOption> for ModelOptionView {
    fn from(model: ffi::ChatModelOption) -> Self {
        Self {
            alias: model.alias,
            label: model.label,
            detail: model.detail,
            account: model.account,
            section: model.section,
            billed: model.billed,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffortOptionView {
    pub level: String,
    pub label: String,
    pub rank: u8,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposerInfoView {
    pub models: Vec<ModelOptionView>,
    pub efforts: Vec<EffortOptionView>,
    pub current_model: Option<String>,
    pub current_model_alias: Option<String>,
    /// What a new session started in Mirador can run: `models`, then those of each key saved.
    pub launch_models: Vec<ModelOptionView>,
    /// The one it gets without a pick, when « Compte par défaut » is a key.
    pub launch_default: Option<ModelOptionView>,
    pub current_effort: Option<String>,
    /// Ultracode was turned on in the session, as far as its transcript tells.
    pub ultracode: bool,
    /// The model and the effort of the session can be changed from Mirador: not here, where
    /// nothing is pasted into the editor.
    pub model_and_effort: bool,
    pub model_and_effort_help: String,
    /// How they go to a new session started in Mirador, where they always can.
    pub launch_model_and_effort_help: String,
    pub attachments: bool,
    pub attachments_help: String,
    pub commands_help: String,
    pub folder: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenKind {
    Mention,
    Command,
}

/// The `@…` or leading `/…` word under the caret, in UTF-16 units (JavaScript's).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposerTokenView {
    pub kind: TokenKind,
    pub query: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    File,
    Image,
}

/// A file joined to the next message: dropped, pasted or picked.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentView {
    pub kind: AttachmentKind,
    /// Absolute: the core copies it into the project when it is outside.
    pub path: String,
    pub name: String,
    /// An image's « 1462×682 »; `None` for a file, or when the image does not tell.
    pub size_label: Option<String>,
}

/// One page of a list (core `paging`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSliceView {
    pub page: u32,
    pub pages: u32,
    pub start: u32,
    pub end: u32,
    /// « 1–10 sur 43 ».
    pub label: String,
    pub has_previous: bool,
    pub has_next: bool,
}

// MARK: - Commands
//
// `mirador-ffi` keeps its chat views in private modules: they are read here field by field,
// inside the closures that receive them.

/// The sessions of the last days, in the core's order; with the launched request's fate.
#[tauri::command]
pub async fn chat_conversations(
    mirador: State<'_, Mirador>,
    launched: Option<LaunchArg>,
) -> CommandResult<ConversationList> {
    off_main(&mirador, move |core| {
        let now = ffi::current_time_ms();
        let items: Vec<ConversationView> = core
            .conversations()?
            .into_iter()
            .map(|c| ConversationView {
                // The user's last message: Claude's activity does not move a row's time.
                time_label: ffi::time_ago(
                    now,
                    if c.last_prompt_at > 0 {
                        c.last_prompt_at
                    } else {
                        c.last_activity_at
                    },
                ),
                session_id: c.session_id,
                workspace_id: c.workspace_id,
                workspace_name: c.workspace_name,
                one_off: c.one_off,
                title: c.title,
                state: views::session_state(c.state),
                state_label: c.state_label,
                last_message: c.last_message,
                last_activity_at: c.last_activity_at,
                in_editor: c.in_editor,
                folder: c.folder,
                callsign: c.callsign,
                hosted: c.hosted,
                launched_in_mirador: c.launched_in_mirador,
                pinned: c.pinned,
                bookmarked: c.bookmarked,
            })
            .collect();
        let launched = launched.map(|arg| follow_launch(&arg, &items, now));
        Ok(ConversationList { items, launched })
    })
    .await
}

fn follow_launch(arg: &LaunchArg, items: &[ConversationView], now: i64) -> LaunchedStatus {
    let launch = launched::Launch {
        text: &arg.text,
        workspace_id: arg.workspace_id,
        folder: arg.folder.as_deref(),
        at: arg.at,
        known: &arg.known,
    };
    let candidates = items.iter().map(|c| launched::Candidate {
        session_id: &c.session_id,
        workspace_id: c.workspace_id,
        folder: &c.folder,
        title: &c.title,
        last_activity_at: c.last_activity_at,
    });
    match launched::follow(&launch, candidates, now) {
        launched::Outcome::Waiting => LaunchedStatus::Waiting,
        launched::Outcome::Expired => LaunchedStatus::Expired,
        launched::Outcome::Found(session_id) => LaunchedStatus::Found { session_id },
    }
}

/// The last `limit` messages of a session, oldest first; an error when its transcript cannot
/// be read.
#[tauri::command]
pub async fn chat_messages(
    mirador: State<'_, Mirador>,
    session_id: String,
    limit: u32,
) -> CommandResult<Vec<ChatMessageView>> {
    off_main(&mirador, move |core| {
        let now = ffi::current_time_ms();
        Ok(core
            .conversation_messages(session_id, limit)?
            .into_iter()
            .map(|m| ChatMessageView {
                id: m.id,
                role: match m.role {
                    ffi::ChatRole::User => ChatRole::User,
                    ffi::ChatRole::Assistant => ChatRole::Assistant,
                    ffi::ChatRole::Tool => ChatRole::Tool,
                },
                text: m.text,
                detail: m.detail,
                at: m.at,
                output: m.output,
                output_is_error: m.output_is_error,
                diff: m
                    .diff
                    .into_iter()
                    .map(|line| DiffLineView {
                        kind: match line.kind {
                            ffi::DiffKind::Added => DiffKind::Added,
                            ffi::DiffKind::Removed => DiffKind::Removed,
                            ffi::DiffKind::Context => DiffKind::Context,
                            ffi::DiffKind::Hunk => DiffKind::Hunk,
                        },
                        text: line.text,
                        number: line.number,
                    })
                    .collect(),
                added: m.added,
                removed: m.removed,
                tool_name: m.tool_name,
                tool_target: m.tool_target,
                tool_description: m.tool_description,
                tool_meta: m.tool_meta,
                time: if m.at > 0 {
                    ffi::clock_label(m.at)
                } else {
                    String::new()
                },
                day: if m.at > 0 {
                    ffi::thread_day_label(now, m.at)
                } else {
                    String::new()
                },
                images: m
                    .images
                    .into_iter()
                    .map(|i| ChatImageView {
                        path: i.path,
                        name: i.name,
                        size_label: i.size_label,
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
            })
            .collect())
    })
    .await
}

/// « Opus 5.5 · effort très élevé », from the session's transcript; `None` when it does not
/// tell.
#[tauri::command]
pub async fn chat_model(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<Option<String>> {
    off_main(
        &mirador,
        move |core| Ok(core.conversation_model(session_id)),
    )
    .await
}

// MARK: - Réponse proposée

/// « Réponse proposée » in Réglages, in the core's words: what leaves the machine, with which
/// key.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplySuggestionSettingView {
    pub title: String,
    pub detail: String,
    /// A TypeSafe or Anthropic key is saved: the switch can be turned on.
    pub available: bool,
}

/// The reply to propose in the composer once Claude's turn is over, when « Réponse proposée »
/// is on; `None` otherwise or on any failure. Asks Jev and Claude Haiku (a few seconds at
/// most, once per message): off the main thread. Nothing is sent to Claude from here.
#[tauri::command]
pub async fn reply_suggestion(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<Option<String>> {
    off_main(&mirador, move |core| Ok(core.reply_suggestion(session_id))).await
}

#[tauri::command]
pub async fn reply_suggestion_setting(
    mirador: State<'_, Mirador>,
) -> CommandResult<ReplySuggestionSettingView> {
    off_main(&mirador, |core| {
        let view = core.reply_suggestion_setting();
        Ok(ReplySuggestionSettingView {
            title: view.title,
            detail: view.detail,
            available: view.available,
        })
    })
    .await
}

/// While the plan's usage is unknown: why, in the core's words.
#[tauri::command]
pub async fn usage_missing_label(mirador: State<'_, Mirador>) -> CommandResult<String> {
    off_main(&mirador, |core| {
        let hook = hook::hook_path()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(core.usage_missing_label(hook))
    })
    .await
}

/// The conversation was shown in Mirador: « À relire » becomes « Au repos » (core `review`).
#[tauri::command]
pub async fn mark_session_read(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.mark_session_read(session_id)).await
}

/// The chat shows this session's conversation in the focused main window (`None`: no longer).
/// Its requests are answered there: the floating window leaves them out, without a sound.
#[tauri::command]
pub fn set_focused_conversation(mirador: State<'_, Mirador>, session_id: Option<String>) {
    mirador.set_focused_conversation(session_id);
}

/// « Liens et fichiers » : every link and file of the conversation, in the order sent.
#[tauri::command]
pub async fn chat_links(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<ConversationLinksView> {
    off_main(&mirador, move |core| {
        let found = core.conversation_links(session_id, ffi::ChatLinkFilter::All)?;
        Ok(ConversationLinksView {
            items: found
                .items
                .into_iter()
                .map(|link| ChatLinkView {
                    kind: match link.kind {
                        ffi::ChatLinkKind::File => LinkKind::File,
                        ffi::ChatLinkKind::Image => LinkKind::Image,
                        ffi::ChatLinkKind::Link => LinkKind::Link,
                    },
                    sender: match link.sender {
                        ffi::ChatLinkSender::User => LinkSender::User,
                        ffi::ChatLinkSender::Claude => LinkSender::Claude,
                    },
                    name: link.name,
                    target: link.target,
                    open: link.open,
                    label: link.label,
                    sender_label: link.sender_label,
                    at: link.at,
                    time: link.time,
                    message_id: link.message_id,
                    messages_from_end: link.messages_from_end,
                    count: link.count,
                })
                .collect(),
            total: found.total,
            files: found.files,
            links: found.links,
            message_count: found.message_count,
            complete: found.complete,
        })
    })
    .await
}

/// « Modifications » : the files Claude changed in the conversation, the latest first.
#[tauri::command]
pub async fn chat_changes(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<ConversationChangesView> {
    off_main(&mirador, move |core| {
        let found = core.conversation_changes(session_id)?;
        Ok(ConversationChangesView {
            files: found
                .files
                .into_iter()
                .map(|file| ChangedFileView {
                    name: file.name,
                    path: file.path,
                    label: file.label,
                    added: file.added,
                    removed: file.removed,
                    time: file.time,
                    message_id: file.message_id,
                    messages_from_end: file.messages_from_end,
                })
                .collect(),
            added_label: found.added_label,
            removed_label: found.removed_label,
        })
    })
    .await
}

/// « Rechercher dans la conversation » : the messages holding the words, over the whole
/// transcript, oldest first.
#[tauri::command]
pub async fn chat_search(
    mirador: State<'_, Mirador>,
    session_id: String,
    query: String,
) -> CommandResult<Vec<ConversationHitView>> {
    off_main(&mirador, move |core| {
        Ok(core
            .search_conversation(session_id, query)?
            .into_iter()
            .map(|hit| ConversationHitView {
                message_id: hit.message_id,
                messages_from_end: hit.messages_from_end,
            })
            .collect())
    })
    .await
}

/// The composer's models, efforts and help lines for a target.
#[tauri::command]
pub async fn chat_composer_info(
    mirador: State<'_, Mirador>,
    target: TargetArg,
) -> CommandResult<ComposerInfoView> {
    off_main(&mirador, move |core| {
        let is_new = !matches!(target, TargetArg::Session { .. });
        let mut info = core.chat_composer_info(target.ffi());
        // A new conversation in the editor: shown, not chosen, in this app.
        if is_new {
            info.model_and_effort_help = tr!(
                "Le lien de l'extension ne transmet que la demande : modèle et effort se choisissent dans l'éditeur."
            )
            .to_string();
        }
        Ok(ComposerInfoView {
            models: info.models.into_iter().map(Into::into).collect(),
            efforts: info
                .efforts
                .into_iter()
                .map(|e| EffortOptionView {
                    level: e.level,
                    label: e.label,
                    rank: e.rank,
                })
                .collect(),
            current_model: info.current_model,
            current_model_alias: info.current_model_alias,
            launch_models: info.launch_models.into_iter().map(Into::into).collect(),
            launch_default: info.launch_default.map(Into::into),
            current_effort: info.current_effort,
            ultracode: info.ultracode,
            model_and_effort: !is_new && info.model_and_effort,
            model_and_effort_help: info.model_and_effort_help,
            launch_model_and_effort_help: info.launch_model_and_effort_help,
            attachments: info.attachments,
            attachments_help: info.attachments_help,
            commands_help: info.commands_help,
            folder: info.folder,
        })
    })
    .await
}

/// Files listed for `@`, best first.
const FILES_LIMIT: u32 = 40;

/// The project's files matching `query`, for `@` (`.gitignore` respected).
#[tauri::command]
pub async fn chat_files(
    mirador: State<'_, Mirador>,
    target: TargetArg,
    query: String,
) -> CommandResult<Vec<WorkspaceFileView>> {
    off_main(&mirador, move |core| {
        Ok(core
            .chat_files(target.ffi(), query, FILES_LIMIT)
            .into_iter()
            .map(|f| WorkspaceFileView {
                path: f.path,
                name: f.name,
                dir: f.dir,
            })
            .collect())
    })
    .await
}

/// The `/` commands matching `query`: the extension's, the user's, the project's, skills.
#[tauri::command]
pub async fn chat_commands(
    mirador: State<'_, Mirador>,
    target: TargetArg,
    query: String,
) -> CommandResult<Vec<SlashCommandView>> {
    off_main(&mirador, move |core| {
        Ok(core
            .chat_commands(target.ffi(), query)
            .into_iter()
            .map(|c| SlashCommandView {
                name: c.name,
                detail: c.detail,
                argument_hint: c.argument_hint,
                source: match c.source {
                    ffi::SlashCommandSource::BuiltIn => CommandSource::BuiltIn,
                    ffi::SlashCommandSource::User => CommandSource::User,
                    ffi::SlashCommandSource::Project => CommandSource::Project,
                },
                is_skill: c.is_skill,
                unavailable: c.unavailable,
            })
            .collect())
    })
    .await
}

/// The message as Claude Code will get it: the text, then the files as `@path` (those outside
/// the project copied into it first). Only after the user's ↩ or click: it writes into the
/// project.
#[tauri::command]
pub async fn compose_chat_message(
    mirador: State<'_, Mirador>,
    target: TargetArg,
    text: String,
    mentions: Vec<String>,
    attachments: Vec<String>,
) -> CommandResult<String> {
    off_main(&mirador, move |core| {
        core.compose_chat_message(target.ffi(), text, mentions, attachments)
    })
    .await
}

/// The `@…` or leading `/…` word the caret is in (UTF-16 offsets), if any. Pure and quick.
#[tauri::command]
pub fn composer_token(text: String, caret: usize) -> Option<ComposerTokenView> {
    compose::token_at(&text, caret).map(|token| ComposerTokenView {
        kind: match token.kind {
            compose::TokenKind::Mention => TokenKind::Mention,
            compose::TokenKind::Command => TokenKind::Command,
        },
        query: token.query,
        start: token.start,
        end: token.end,
    })
}

// MARK: - Joined files

/// Files dropped on the composer (paths from the system): folders and missing files left out.
#[tauri::command]
pub fn inspect_attachments(paths: Vec<String>) -> Vec<AttachmentView> {
    paths
        .into_iter()
        .filter(|path| Path::new(path).is_file())
        .map(|path| attachment(PathBuf::from(path)))
        .collect()
}

fn attachment(path: PathBuf) -> AttachmentView {
    let text = path.to_string_lossy().into_owned();
    let image = chat_tools::is_image_path(&text);
    AttachmentView {
        kind: if image {
            AttachmentKind::Image
        } else {
            AttachmentKind::File
        },
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| text.clone()),
        size_label: if image { size_label(&path) } else { None },
        path: text,
    }
}

/// « 1462×682 », in the core's words, from the image's first bytes.
fn size_label(path: &Path) -> Option<String> {
    let (width, height) = images::file_size(path)?;
    images::ChatImage {
        path: String::new(),
        name: String::new(),
        width,
        height,
    }
    .size_label()
}

/// The header that carries a pasted or picked file's name (percent-encoded).
const NAME_HEADER: &str = "x-file-name";

/// A file pasted or picked in the web view, which only hands over its bytes: written in the
/// temporary folder (`Mirador/Images`, `Mirador/Fichiers`), then joined like a dropped one. Its
/// chip keeps the name it came with (« image.png »), even when the folder numbered the file.
#[tauri::command]
pub async fn save_attachment(request: Request<'_>) -> CommandResult<AttachmentView> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(tr!("Fichier illisible.").to_string());
    };
    let name = request
        .headers()
        .get(NAME_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(percent_decode)
        .unwrap_or_default();
    let name = Path::new(&name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| tr!("fichier").to_string());
    if bytes.len() as u64 > compose::MAX_ATTACHMENT_BYTES {
        return Err(compose::ComposeError::TooLarge(name).to_string());
    }
    let bytes = bytes.clone();
    tauri::async_runtime::spawn_blocking(move || write_attachment(&name, &bytes))
        .await
        .map_err(|e| e.to_string())?
}

fn write_attachment(name: &str, bytes: &[u8]) -> CommandResult<AttachmentView> {
    let folder = std::env::temp_dir()
        .join("Mirador")
        .join(if chat_tools::is_image_path(name) {
            "Images"
        } else {
            "Fichiers"
        });
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = free_path(&folder, name);
    std::fs::write(&path, bytes)
        .map_err(|e| compose::ComposeError::Copy(e.to_string()).to_string())?;
    Ok(AttachmentView {
        name: name.to_string(),
        ..attachment(path)
    })
}

/// `name` in `folder`, or `stem-2.ext`, `stem-3.ext`… when it is taken.
fn free_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let extension = path.extension().map(|e| e.to_string_lossy().into_owned());
    (2..)
        .map(|index| {
            let file = match &extension {
                Some(ext) => format!("{stem}-{index}.{ext}"),
                None => format!("{stem}-{index}"),
            };
            folder.join(file)
        })
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}

/// `%C3%A9` → `é`; what is not a valid escape stays as is.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let Some(value) = bytes
                .get(index + 1..index + 3)
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            out.push(value);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Largest image served to the web view: what can be joined to a message.
const PREVIEW_BYTES: u64 = compose::MAX_ATTACHMENT_BYTES;

/// The bytes of an image, for a chip's thumbnail and its preview: a joined file, an image of
/// a user's message, one Claude showed. Images only: the web view reads no other file.
#[tauri::command]
pub async fn attachment_preview(path: String) -> CommandResult<Response> {
    tauri::async_runtime::spawn_blocking(move || {
        let file = Path::new(&path);
        let small = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= PREVIEW_BYTES);
        if !chat_tools::is_image_path(&path) || !small {
            return Err(tr!("Pas d’aperçu.").to_string());
        }
        std::fs::read(file)
            .map(Response::new)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// « Ouvrir » on a link or a file of « Liens et fichiers » : a web page, or a file still there.
#[tauri::command]
pub fn open_link(app: AppHandle, target: String) -> CommandResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let lower = target.to_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return app
            .opener()
            .open_url(&target, None::<&str>)
            .map_err(|e| tr!("Impossible d’ouvrir {0} : {1}", target, e));
    }
    let path = Path::new(&target);
    if path.is_absolute() && path.exists() {
        return app
            .opener()
            .open_path(&target, None::<&str>)
            .map_err(|e| tr!("Impossible d’ouvrir {0} : {1}", target, e));
    }
    Err(tr!("{0} n’est plus là.", target))
}

// MARK: - Requests and pages

/// What Claude wrote just before the request received at `received_at`, Markdown; `None` when
/// it wrote nothing or the transcript cannot be read.
#[tauri::command]
pub async fn request_context(
    mirador: State<'_, Mirador>,
    session_id: String,
    received_at: i64,
) -> CommandResult<Option<String>> {
    off_main(&mirador, move |core| {
        Ok(core.request_context(session_id, received_at))
    })
    .await
}

/// Page `page` (from 0) of a list of `total` items, `page_size` a page, in the core's words.
#[tauri::command]
pub fn page_slice(total: u32, page_size: u32, page: u32) -> PageSliceView {
    let slice = mirador_core::paging::slice(total, page_size, page);
    PageSliceView {
        has_previous: slice.has_previous(),
        has_next: slice.has_next(),
        page: slice.page,
        pages: slice.pages,
        start: slice.start,
        end: slice.end,
        label: slice.label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_file_name() {
        assert_eq!(percent_decode("caf%C3%A9%20noir.png"), "café noir.png");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%zzb"), "a%zzb");
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let folder = std::env::temp_dir().join(format!("mirador-free-path-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("image.png"), b"x").unwrap();
        std::fs::write(folder.join("image-2.png"), b"x").unwrap();
        assert_eq!(free_path(&folder, "image.png"), folder.join("image-3.png"));
        assert_eq!(free_path(&folder, "notes"), folder.join("notes"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_pasted_image_keeps_its_name_and_tells_its_size() {
        // A PNG's signature and header: 1462 × 682.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend_from_slice(&1462u32.to_be_bytes());
        png.extend_from_slice(&682u32.to_be_bytes());
        let name = format!("mirador-paste-{}.png", std::process::id());
        let first = write_attachment(&name, &png).unwrap();
        let second = write_attachment(&name, &png).unwrap();
        assert_eq!(first.kind, AttachmentKind::Image);
        assert_eq!(first.size_label.as_deref(), Some("1462×682"));
        assert_eq!(
            (first.name.as_str(), second.name.as_str()),
            (name.as_str(), name.as_str())
        );
        assert_ne!(first.path, second.path);
        std::fs::remove_file(&first.path).unwrap();
        std::fs::remove_file(&second.path).unwrap();
    }

    #[test]
    fn a_launch_is_followed_by_the_core() {
        let item = ConversationView {
            session_id: "s1".into(),
            workspace_id: Some(3),
            workspace_name: "app".into(),
            one_off: false,
            title: "Corrige le bug".into(),
            state: SessionState::Running,
            state_label: "En cours".into(),
            last_message: None,
            last_activity_at: 2_000,
            time_label: "à l’instant".into(),
            in_editor: true,
            folder: "~/app".into(),
            callsign: "APP".into(),
            hosted: false,
            launched_in_mirador: false,
            pinned: false,
            bookmarked: false,
        };
        let arg = LaunchArg {
            text: "Corrige le bug".into(),
            workspace_id: Some(3),
            folder: None,
            at: 1_000,
            known: Vec::new(),
        };
        assert_eq!(
            follow_launch(&arg, std::slice::from_ref(&item), 3_000),
            LaunchedStatus::Found {
                session_id: "s1".into()
            }
        );
        let known = LaunchArg {
            known: vec!["s1".into()],
            ..arg
        };
        assert_eq!(
            follow_launch(&known, std::slice::from_ref(&item), 3_000),
            LaunchedStatus::Waiting
        );
    }

    #[test]
    fn a_launch_without_workspace_is_found_in_its_scratch_folder() {
        let item = ConversationView {
            session_id: "s2".into(),
            workspace_id: None,
            workspace_name: "Ponctuelle".into(),
            one_off: true,
            title: "Une autre formulation".into(),
            state: SessionState::Running,
            state_label: "En cours".into(),
            last_message: None,
            last_activity_at: 2_000,
            time_label: "à l’instant".into(),
            in_editor: true,
            folder: "~/Mirador".into(),
            callsign: "MIRADOR".into(),
            hosted: false,
            launched_in_mirador: false,
            pinned: false,
            bookmarked: false,
        };
        let arg = LaunchArg {
            text: "Convertis ces factures".into(),
            workspace_id: None,
            folder: Some("~/Mirador".into()),
            at: 1_000,
            known: Vec::new(),
        };
        assert_eq!(
            follow_launch(&arg, std::slice::from_ref(&item), 3_000),
            LaunchedStatus::Found {
                session_id: "s2".into()
            }
        );
        let elsewhere = LaunchArg {
            folder: Some("~/scratch".into()),
            ..arg
        };
        assert_eq!(
            follow_launch(&elsewhere, &[item], 3_000),
            LaunchedStatus::Waiting
        );
    }

    #[test]
    fn a_page_comes_from_the_core() {
        let page = page_slice(43, 10, 9);
        assert_eq!((page.page, page.start, page.end), (4, 40, 43));
        assert_eq!(page.label, "41–43 sur 43");
        assert!(page.has_previous && !page.has_next);
    }
}

/// One workspace of the overview, for its order.
#[derive(Deserialize)]
pub struct OverviewOrderArg {
    waits: bool,
    runs: bool,
    open: bool,
}

/// The overview's workspaces in the core's order (those that wait, then run, then are open,
/// each keeping its place); the indexes, in that order.
#[tauri::command]
pub fn overview_order(items: Vec<OverviewOrderArg>) -> Vec<u32> {
    let flags: Vec<(bool, bool, bool)> = items.iter().map(|i| (i.waits, i.runs, i.open)).collect();
    mirador_core::present::overview_order(&flags)
        .into_iter()
        .map(|i| u32::try_from(i).unwrap_or(u32::MAX))
        .collect()
}
