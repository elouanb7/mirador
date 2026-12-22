//! The chat's composer and « Liens et fichiers », as Swift sees them. The work is in
//! `mirador_core::chat_tools`; this file only crosses the bridge.

use super::{CoreError, MiradorCore, failed};
use mirador_core::api_keys::{KeyState, Provider};
use mirador_core::chat_tools::{self, Route, commands, compose, files, links};
use mirador_core::model::PermissionMode;
use mirador_core::settings::AppSettings;
use mirador_core::{conversation, permission_modes, session_accounts, tr};
use std::path::{Path, PathBuf};

/// Where a chat message goes.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ChatTarget {
    /// A conversation open in the editor: the message is a follow-up.
    Session { session_id: String },
    /// A new session in this workspace: the request is pre-filled in the editor.
    Workspace { workspace_id: i64 },
    /// « Sans workspace » : a new session in the scratch folder of Réglages (`~/Mirador` by
    /// default), one-off.
    Scratch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChatLinkKind {
    File,
    Image,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChatLinkSender {
    /// « Moi ».
    User,
    Claude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChatLinkFilter {
    All,
    /// Files and images.
    Files,
    Links,
}

/// One item of « Liens et fichiers ».
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatLinkView {
    pub kind: ChatLinkKind,
    pub sender: ChatLinkSender,
    /// Short: a path relative to the session's folder, an address without `https://`.
    pub name: String,
    /// The full path, address, or query.
    pub target: String,
    /// What « Ouvrir » opens (an address, a file's path); `None` for a search or a pasted
    /// image.
    pub open: Option<String>,
    /// « Lu », « Modifié · +42 −9 », « Créé », « Image », « Lien ».
    pub label: String,
    /// « Moi » or « Claude ».
    pub sender_label: String,
    /// Milliseconds; 0 when unknown.
    pub at: i64,
    /// « 17:52 ».
    pub time: String,
    /// The thread's message it belongs to.
    pub message_id: String,
    /// Messages from that one to the last, both counted: how many the thread must hold.
    pub messages_from_end: u64,
    /// Events merged into this item (« Lu 3 fois »).
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConversationLinksView {
    /// In the order they were sent.
    pub items: Vec<ChatLinkView>,
    /// Items without filter, files and images, links.
    pub total: u32,
    pub files: u32,
    pub links: u32,
    /// The conversation's chat messages, as far as it was read.
    pub message_count: u64,
    /// `false` when the transcript was too long to be read from its start.
    pub complete: bool,
}

/// A file Claude changed in a conversation.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFileView {
    /// Relative to the session's folder, else `~/…`.
    pub name: String,
    /// The full path.
    pub path: String,
    /// Claude made it in this conversation.
    pub created: bool,
    /// « Créé », « Modifié », « Modifié 3 fois ».
    pub label: String,
    pub added: u32,
    pub removed: u32,
    /// « 17:52 », the latest change.
    pub time: String,
    /// The latest change's message in the thread.
    pub message_id: String,
    /// Messages from that one to the last, both counted: how many the thread must hold.
    pub messages_from_end: u64,
}

/// « Modifications » : the latest changed first, and the lines added and removed in all.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConversationChangesView {
    pub files: Vec<ChangedFileView>,
    pub added: u32,
    pub removed: u32,
    /// « +2,8 k », « −217 »: for the header; empty when there is none.
    pub added_label: String,
    pub removed_label: String,
    /// `false` when the transcript was too long to be read from its start.
    pub complete: bool,
}

/// A message holding the words searched.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConversationHit {
    pub message_id: String,
    /// Messages from that one to the last, both counted: how many the thread must hold.
    pub messages_from_end: u64,
}

/// A file of the workspace, for `@`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WorkspaceFileView {
    /// Relative to the folder: what goes after `@`.
    pub path: String,
    pub name: String,
    /// The folder, relative; empty at the root.
    pub dir: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SlashCommandSource {
    BuiltIn,
    User,
    Project,
}

/// A `/` command of the composer's menu.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SlashCommandView {
    /// `/compact`, `/frontend:component`.
    pub name: String,
    pub detail: String,
    /// `[branche]`.
    pub argument_hint: Option<String>,
    pub source: SlashCommandSource,
    pub is_skill: bool,
    /// Why it cannot go from here, in a line; `None` when it can.
    pub unavailable: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatModelOption {
    /// `opus`, or another provider's id (`kimi-k3[1m]`).
    pub alias: String,
    /// « Opus 5.5 ».
    pub label: String,
    /// « par défaut ».
    pub detail: String,
    /// Who pays: goes with the alias in `ChatSessionChoice`. `None` where only the subscription
    /// is offered.
    #[uniffi(default = None)]
    pub account: Option<String>,
    /// The title it goes under (« Abonnement Claude », « API · DeepSeek, facturé au token »),
    /// when there are several accounts.
    #[uniffi(default = None)]
    pub section: Option<String>,
    /// Paid with a key, by the token.
    #[uniffi(default = false)]
    pub billed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatEffortOption {
    /// `xhigh`.
    pub level: String,
    /// « Très élevé ».
    pub label: String,
    /// 1 to 5.
    pub rank: u8,
}

/// What the composer offers for a target, and what it cannot carry, in words.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatComposerInfo {
    pub models: Vec<ChatModelOption>,
    pub efforts: Vec<ChatEffortOption>,
    /// The session's model (« Opus 5.5 »), read from its transcript; `None` for a new
    /// session or when it does not tell.
    pub current_model: Option<String>,
    /// The matching alias of `models`, when one matches.
    pub current_model_alias: Option<String>,
    /// What a new session started in Mirador can run: `models`, then those of each key saved.
    #[uniffi(default = [])]
    pub launch_models: Vec<ChatModelOption>,
    /// The one of `launch_models` a new session gets without a pick, when « Compte par défaut »
    /// is a key.
    #[uniffi(default = None)]
    pub launch_default: Option<ChatModelOption>,
    /// The session's effort level (`xhigh`).
    pub current_effort: Option<String>,
    /// Ultracode was turned on in the session, as far as its transcript tells.
    pub ultracode: bool,
    /// The model and the effort can be chosen from Mirador (through the editor).
    pub model_and_effort: bool,
    /// How the choice goes, or why there is none.
    pub model_and_effort_help: String,
    /// The same for a new session started in Mirador's terminal, where they always can.
    pub launch_model_and_effort_help: String,
    /// Files can be mentioned and joined.
    pub attachments: bool,
    pub attachments_help: String,
    pub commands_help: String,
    /// The folder the files are listed from and joined to, `~/…`.
    pub folder: Option<String>,
}

/// How freely a session works: Claude Code's permission modes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, uniffi::Enum,
)]
#[serde(rename_all = "camelCase")]
pub enum PermissionModeKind {
    Supervised,
    AcceptEdits,
    Plan,
    Auto,
    DontAsk,
    FullAccess,
}

impl From<PermissionMode> for PermissionModeKind {
    fn from(mode: PermissionMode) -> Self {
        match mode {
            PermissionMode::Supervised => Self::Supervised,
            PermissionMode::AcceptEdits => Self::AcceptEdits,
            PermissionMode::Plan => Self::Plan,
            PermissionMode::Auto => Self::Auto,
            PermissionMode::DontAsk => Self::DontAsk,
            PermissionMode::FullAccess => Self::FullAccess,
        }
    }
}

impl From<PermissionModeKind> for PermissionMode {
    fn from(mode: PermissionModeKind) -> Self {
        match mode {
            PermissionModeKind::Supervised => Self::Supervised,
            PermissionModeKind::AcceptEdits => Self::AcceptEdits,
            PermissionModeKind::Plan => Self::Plan,
            PermissionModeKind::Auto => Self::Auto,
            PermissionModeKind::DontAsk => Self::DontAsk,
            PermissionModeKind::FullAccess => Self::FullAccess,
        }
    }
}

/// A line of « Autorisations », in « Lancer »'s list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PermissionModeOption {
    /// `None`: Claude Code's own setting, the first line.
    pub mode: Option<PermissionModeKind>,
    pub label: String,
    pub detail: String,
    /// Why it cannot be picked.
    pub unavailable: Option<String>,
}

/// What « Lancer dans Mirador » offers, Claude Code's setting first. Reads two small files.
#[uniffi::export]
pub fn permission_mode_options() -> Vec<PermissionModeOption> {
    permission_modes::launch_options(&mirador_core::paths::home())
        .into_iter()
        .map(|option| PermissionModeOption {
            mode: option.mode.map(Into::into),
            label: option.label,
            detail: option.detail,
            unavailable: option.unavailable,
        })
        .collect()
}

/// What « Accès complet » means, in a copy or in the project itself.
#[uniffi::export]
pub fn full_access_notice(in_copy: bool) -> String {
    permission_modes::full_access_notice(in_copy)
}

/// The model, the effort and Ultracode picked in the composer; `None`: left as they are.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Record,
)]
#[serde(rename_all = "camelCase")]
pub struct ChatSessionChoice {
    /// `opus`.
    pub model: Option<String>,
    /// `xhigh`.
    pub effort: Option<String>,
    pub ultracode: Option<bool>,
    /// Who pays a session started in Mirador: a provider's account (`deepseek`), or
    /// `subscription`; `None`: « Compte par défaut ».
    #[uniffi(default = None)]
    #[serde(default)]
    pub account: Option<String>,
    /// How freely a session started in Mirador works; `None`: Claude Code's own setting. Not
    /// for a conversation already open.
    #[uniffi(default = None)]
    pub permission_mode: Option<PermissionModeKind>,
}

impl From<ChatSessionChoice> for compose::SessionChoice {
    fn from(choice: ChatSessionChoice) -> Self {
        Self {
            model: choice.model,
            effort: choice.effort,
            ultracode: choice.ultracode,
            account: choice.account,
            permission_mode: choice.permission_mode.map(Into::into),
        }
    }
}

/// What to send in a conversation open in the editor, each as a message of its own, before the
/// user's: `/model opus`, `/effort high`. Claude Code applies them for this session only.
#[uniffi::export]
pub fn session_choice_commands(choice: ChatSessionChoice) -> Vec<String> {
    compose::SessionChoice::from(choice).commands()
}

fn model_option(model: compose::ModelOption) -> ChatModelOption {
    ChatModelOption {
        alias: model.alias,
        label: model.label,
        detail: model.detail,
        account: None,
        section: None,
        billed: false,
    }
}

/// The models a new session can run, by account: the subscription's, then those of `providers`
/// (the keys saved). One account has no title. And the one a session gets without a pick, when
/// the settings' default account is a key.
fn models_by_account(
    providers: &[Provider],
    settings: &AppSettings,
) -> (Vec<ChatModelOption>, Option<ChatModelOption>) {
    let mut offered: Vec<ChatModelOption> =
        compose::models().into_iter().map(model_option).collect();
    if !providers.is_empty() {
        for model in &mut offered {
            model.account = Some(session_accounts::SUBSCRIPTION.to_string());
            model.section = Some(tr!("Abonnement Claude").to_string());
        }
    }
    for provider in providers {
        offered.extend(
            session_accounts::models(*provider, settings)
                .into_iter()
                .map(|model| ChatModelOption {
                    account: Some(provider.account().to_string()),
                    section: Some(tr!("API · {0}, facturé au token", provider.name())),
                    billed: true,
                    ..model_option(model)
                }),
        );
    }
    let default = settings.session_account.as_ref().and_then(|account| {
        offered
            .iter()
            .find(|model| model.account.as_ref() == Some(account))
            .cloned()
    });
    (offered, default)
}

impl MiradorCore {
    fn launch_models(&self) -> (Vec<ChatModelOption>, Option<ChatModelOption>) {
        let keys = self.api_key_service();
        let saved: Vec<Provider> = Provider::ALL
            .into_iter()
            .filter(|p| p.runs_sessions() && keys.state(*p) == KeyState::Present)
            .collect();
        models_by_account(&saved, &self.handle.app_settings().unwrap_or_default())
    }
}

#[uniffi::export]
impl MiradorCore {
    /// « Liens et fichiers » of a session: every link and file, in the order they were sent,
    /// with who sent it and what happened to it. Reads its transcript (whole the first time,
    /// then only what was appended): call it off the main thread.
    pub fn conversation_links(
        &self,
        session_id: String,
        filter: ChatLinkFilter,
    ) -> Result<ConversationLinksView, CoreError> {
        let filter = match filter {
            ChatLinkFilter::All => links::LinkFilter::All,
            ChatLinkFilter::Files => links::LinkFilter::Files,
            ChatLinkFilter::Links => links::LinkFilter::Links,
        };
        let found = self
            .handle
            .conversation_links(&session_id, filter)
            .map_err(failed)?;
        Ok(ConversationLinksView {
            items: found.items.into_iter().map(link_view).collect(),
            total: found.total,
            files: found.files,
            links: found.links,
            message_count: found.message_count,
            complete: found.complete,
        })
    }

    /// « Modifications » of a session: the files Claude changed, with the lines added and
    /// removed. Reads its transcript, like `conversation_links`: off the main thread.
    pub fn conversation_changes(
        &self,
        session_id: String,
    ) -> Result<ConversationChangesView, CoreError> {
        let changes = self
            .handle
            .conversation_changes(&session_id)
            .map_err(failed)?;
        Ok(ConversationChangesView {
            added_label: signed_count('+', changes.added),
            removed_label: signed_count('−', changes.removed),
            added: changes.added,
            removed: changes.removed,
            complete: changes.complete,
            files: changes
                .files
                .into_iter()
                .map(|f| ChangedFileView {
                    name: f.name,
                    path: f.path,
                    created: f.created,
                    label: f.label,
                    added: f.added,
                    removed: f.removed,
                    time: f.time,
                    message_id: f.message_id,
                    messages_from_end: f.messages_from_end,
                })
                .collect(),
        })
    }

    /// « Rechercher dans la conversation » : the messages holding `query`, oldest first, over
    /// the whole transcript; case and accents do not count. Off the main thread.
    pub fn search_conversation(
        &self,
        session_id: String,
        query: String,
    ) -> Result<Vec<ConversationHit>, CoreError> {
        Ok(self
            .handle
            .search_conversation(&session_id, &query)
            .map_err(failed)?
            .hits
            .into_iter()
            .map(|hit| ConversationHit {
                message_id: hit.message_id,
                messages_from_end: hit.messages_from_end,
            })
            .collect())
    }

    /// The composer's models, efforts and help lines for a target, with the session's model
    /// and effort. Reads its transcript: call it off the main thread.
    pub fn chat_composer_info(&self, target: ChatTarget) -> ChatComposerInfo {
        let route = route(&target);
        let (model, effort) = match &target {
            ChatTarget::Session { session_id } => self
                .handle
                .conversation_model_parts(session_id)
                .unwrap_or_default(),
            ChatTarget::Workspace { .. } | ChatTarget::Scratch => (None, None),
        };
        let (ultracode, hosted) = match &target {
            ChatTarget::Session { session_id } => (
                self.handle.conversation_ultracode(session_id),
                self.handle.hosted().is_running(session_id),
            ),
            ChatTarget::Workspace { .. } | ChatTarget::Scratch => (false, false),
        };
        let models = compose::models();
        let alias = model.as_deref().and_then(compose::model_alias);
        let mut capabilities = compose::capabilities(route);
        if hosted && let ChatTarget::Session { session_id } = &target {
            let fixed = self.handle.fixed_model(session_id);
            capabilities.model_and_effort = fixed.is_none();
            capabilities.model_and_effort_help = fixed.unwrap_or_else(compose::hosted_model_help);
        }
        let (launch_models, launch_default) = match target {
            ChatTarget::Session { .. } => (Vec::new(), None),
            ChatTarget::Workspace { .. } | ChatTarget::Scratch => self.launch_models(),
        };
        ChatComposerInfo {
            models: models.into_iter().map(model_option).collect(),
            launch_models,
            launch_default,
            efforts: compose::efforts()
                .into_iter()
                .map(|e| ChatEffortOption {
                    level: e.level,
                    label: e.label,
                    rank: e.rank,
                })
                .collect(),
            current_model: model.as_deref().map(conversation::model_label),
            current_model_alias: alias,
            current_effort: effort,
            ultracode,
            model_and_effort: capabilities.model_and_effort,
            model_and_effort_help: capabilities.model_and_effort_help,
            launch_model_and_effort_help: compose::hosted_launch_model_help(),
            attachments: capabilities.attachments,
            attachments_help: capabilities.attachments_help,
            commands_help: capabilities.commands_help,
            folder: self
                .chat_folder(&target)
                .map(|f| mirador_core::present::tilde(&f.to_string_lossy())),
        }
    }

    /// The target's files matching `query`, best first (the latest changed when it is
    /// empty), for `@`. Lists the folder (kept 30 s): call it off the main thread.
    pub fn chat_files(
        &self,
        target: ChatTarget,
        query: String,
        limit: u32,
    ) -> Vec<WorkspaceFileView> {
        let Some(folder) = self.chat_folder(&target) else {
            return Vec::new();
        };
        self.handle
            .workspace_files(&folder, &query, limit as usize)
            .into_iter()
            .map(|f: files::WorkspaceFile| WorkspaceFileView {
                path: f.path,
                name: f.name,
                dir: f.dir,
            })
            .collect()
    }

    /// The `/` commands matching `query` (what follows `/`): the extension's, then the user's
    /// and the project's commands and skills. Those that cannot go to this target say why.
    pub fn chat_commands(&self, target: ChatTarget, query: String) -> Vec<SlashCommandView> {
        let folder = self.chat_folder(&target);
        commands::commands(folder.as_deref(), route(&target), &query)
            .into_iter()
            .map(|c| SlashCommandView {
                name: c.name,
                detail: c.detail,
                argument_hint: c.argument_hint,
                source: match c.source {
                    commands::CommandSource::BuiltIn => SlashCommandSource::BuiltIn,
                    commands::CommandSource::User => SlashCommandSource::User,
                    commands::CommandSource::Project => SlashCommandSource::Project,
                },
                is_skill: c.is_skill,
                unavailable: c.unavailable,
            })
            .collect()
    }

    /// The message as Claude Code will get it: the text, then the `@` mentions of the files
    /// picked (`mentions`, relative paths) and joined (`attachments`, absolute paths; those
    /// outside the project are copied into its `.mirador/attachments` first). Only after the
    /// user's ↩ or click: it writes into the project.
    pub fn compose_chat_message(
        &self,
        target: ChatTarget,
        text: String,
        mentions: Vec<String>,
        attachments: Vec<String>,
    ) -> Result<String, CoreError> {
        let cited = match target {
            ChatTarget::Session { .. } => compose::Cited::ByFullPath,
            _ => compose::Cited::FromFolder,
        };
        let folder = match target {
            // Created now: the joined files are copied into it.
            ChatTarget::Scratch => self.handle.ready_scratch_folder().map_err(failed)?,
            _ => self
                .chat_folder(&target)
                .ok_or_else(|| failed(tr!("Dossier du projet introuvable.")))?,
        };
        let attachments: Vec<PathBuf> = attachments.into_iter().map(PathBuf::from).collect();
        if !attachments.is_empty() {
            // Copying them removes the old copies: not those a queued task waits with.
            self.handle.keep_queued_files(&folder);
        }
        compose::compose(&folder, &text, &mentions, &attachments, cited)
            .map_err(|e| failed(e.to_string()))
    }
}

impl MiradorCore {
    /// The folder of a target: the session's, the first folder of the workspace (where a new
    /// session of it starts), or the scratch folder (it may not exist yet).
    pub(crate) fn chat_folder(&self, target: &ChatTarget) -> Option<PathBuf> {
        if *target == ChatTarget::Scratch {
            return self.handle.scratch_folder().ok();
        }
        match target {
            ChatTarget::Scratch => None,
            ChatTarget::Session { session_id } => self.handle.session_folder(session_id),
            ChatTarget::Workspace { workspace_id } => {
                let snapshot = self.handle.snapshot().ok()?;
                let workspace = snapshot.workspaces.iter().find(|w| w.id == *workspace_id)?;
                workspace.folders.first().cloned().or_else(|| {
                    let key = Path::new(&workspace.key);
                    if key.is_dir() {
                        Some(key.to_path_buf())
                    } else {
                        key.parent().map(Path::to_path_buf)
                    }
                })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ComposerTokenKind {
    /// `@que`: the project's files.
    Mention,
    /// `/com` at the start: the commands.
    Command,
}

/// The word under the composer's caret that opens a list, in UTF-16 units (NSString's).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ComposerToken {
    pub kind: ComposerTokenKind,
    /// What follows the `@` or the `/`, up to the caret.
    pub query: String,
    /// Where the word starts (its `@` or `/`) and ends: the range a choice replaces.
    pub start: u32,
    pub end: u32,
}

/// The `@…` or leading `/…` word the caret is in (`caret` in UTF-16 units), if any: what the
/// composer's list shows while typing. Pure and quick: fine on the main thread.
#[uniffi::export]
pub fn composer_token(text: String, caret: u32) -> Option<ComposerToken> {
    let token = compose::token_at(&text, caret as usize)?;
    Some(ComposerToken {
        kind: match token.kind {
            compose::TokenKind::Mention => ComposerTokenKind::Mention,
            compose::TokenKind::Command => ComposerTokenKind::Command,
        },
        query: token.query,
        start: u32::try_from(token.start).ok()?,
        end: u32::try_from(token.end).ok()?,
    })
}

/// « +2,8 k », « −217 »; empty for 0.
fn signed_count(sign: char, count: u32) -> String {
    if count == 0 {
        return String::new();
    }
    format!(
        "{sign}{}",
        mirador_core::transcript::tokens::short_count(u64::from(count))
    )
}

fn route(target: &ChatTarget) -> Route {
    match target {
        ChatTarget::Session { .. } => Route::FollowUp,
        ChatTarget::Workspace { .. } | ChatTarget::Scratch => Route::NewSession,
    }
}

fn link_view(link: links::ChatLink) -> ChatLinkView {
    ChatLinkView {
        kind: match link.kind {
            links::LinkKind::File => ChatLinkKind::File,
            links::LinkKind::Image => ChatLinkKind::Image,
            links::LinkKind::Link => ChatLinkKind::Link,
        },
        sender: match link.sender {
            links::Sender::User => ChatLinkSender::User,
            links::Sender::Claude => ChatLinkSender::Claude,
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
    }
}

/// Whether a follow-up starting with `/` may go to the session in `folder` (see
/// `chat_tools::commands::sendable`).
pub(crate) fn sends_command(text: &str, folder: Option<&Path>) -> bool {
    chat_tools::commands::sendable(text, folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_key_the_model_list_is_the_plain_one() {
        let (offered, default) = models_by_account(&[], &AppSettings::default());
        assert_eq!(offered.len(), compose::models().len());
        assert!(
            offered
                .iter()
                .all(|m| m.account.is_none() && m.section.is_none())
        );
        assert_eq!(default, None);
    }

    #[test]
    fn each_key_brings_its_models_under_its_name() {
        let mut settings = AppSettings {
            session_account: Some("zai".into()),
            ..AppSettings::default()
        };
        let keys = [Provider::Anthropic, Provider::Zai, Provider::OpenRouter];
        let (offered, default) = models_by_account(&keys, &settings);
        let mut sections: Vec<&str> = offered
            .iter()
            .filter_map(|m| m.section.as_deref())
            .collect();
        sections.dedup();
        // No model picked in OpenRouter's list yet: nothing to offer.
        assert_eq!(
            sections,
            [
                "Abonnement Claude",
                "API · Anthropic, facturé au token",
                "API · Z.ai, facturé au token"
            ]
        );
        assert_eq!(default.unwrap().alias, "glm-5.4[1m]");
        // The same alias twice: the account tells who pays.
        let opus: Vec<_> = offered.iter().filter(|m| m.alias == "opus").collect();
        assert_eq!(opus[0].account.as_deref(), Some("subscription"));
        assert_eq!(opus[1].account.as_deref(), Some("anthropic"));
        assert!(!opus[0].billed && opus[1].billed);
        settings.session_account = None;
        assert_eq!(models_by_account(&keys, &settings).1, None);
    }
}
