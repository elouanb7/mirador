//! Mirador core: everything that does not depend on the screen.
//!
//! - [`hook_event`] decodes what Claude Code sends to its hooks.
//! - [`protocol`] and [`transport`] carry it over the local socket (one JSON message per line).
//! - [`engine`] turns events into sessions and requests, stored by [`store`] in SQLite.
//! - [`transcript`] reads Claude Code's transcripts: the sessions no hook reports, and the
//!   messages [`conversation`] shows in the chat; [`chat_tools`] adds what the chat's
//!   composer and « Liens et fichiers » need (files for `@`, `/` commands, links and files). [`usage`] keeps the plan's limits handed over
//!   by the status line.
//! - [`codex`] reads the sessions of Codex, beside Claude Code's, into the same model.
//! - [`answer`] renders the user's decision in the format Claude Code expects.
//! - [`detect`] builds the workspace registry from what the editors and Claude Code already record.
//! - [`server`] ties it together; [`client`] talks to it.
//! - [`claude_settings`] merges Mirador's hooks into a Claude Code settings file;
//!   [`integration`] (« Brancher Claude Code ») and [`allow_rules`] (« Toujours autorisé »)
//!   build the settings screen on it.
//! - [`i18n`] translates the interface (« Langue »): French texts are the keys of the shared
//!   catalogs in `core/locales/`.
//! - [`currency`] (« Monnaie ») words the API-equivalent costs in the user's currency, at the
//!   European Central Bank's rate of the day.
//! - [`settings`] holds the app's settings; [`palette`] derives the signal colors from them.
//! - [`picker`] chooses the workspace of a new request (keywords, then the models switched on:
//!   Apple's, Jev, Claude Haiku, Ollama).
//! - [`api_keys`] keeps the Linear, Anthropic and TypeSafe keys in the keychain ([`secrets`]);
//!   [`http`] carries the calls to those providers.
//! - [`linear`] reads the issues labelled « claude », sorts them by workspace and launches them.
//! - [`one_off`] sets sessions without workspace apart from « Non classé » (« Ponctuelle »).
//! - [`editor_windows`] tells which editor window shows which workspace; [`follow_up`] checks a
//!   message typed in Mirador for a conversation open in the editor.
//! - [`reply_suggestion`] offers a short reply when Claude ends with « Fait / À valider /
//!   Suite » (Jev, then Claude Haiku; off by default).
//! - [`hosted`] runs Claude Code in a terminal Mirador owns, the chat as its window
//!   (« Sessions sans éditeur (essai) », off by default).
//! - [`dictation`] turns a recording into the composer's text with a cloud engine (ElevenLabs
//!   Scribe, Wispr Flow; Apple's runs in the Mac app), then has Claude Haiku review it.
//! - [`session_names`] reads the names Claude Code gives a session and renames it as Claude
//!   Code does; [`pins`] keeps the sessions pinned in Mirador; [`bookmarks`] the answers
//!   bookmarked in Mirador, beside Claude Code's; [`conversation_search`] finds a conversation
//!   by its title or its messages.
//! - [`isolation`] (« Copies isolées ») gives a task its own copy of the project (a git worktree
//!   on its own branch), then brings the work back or removes it, on the user's click.
//! - [`review_sheet`] (« À relire ») gathers what a finished task hands over: request, report,
//!   files changed, and the [`checks`] it ran with their proven result.
//! - [`recap`] (« Activité ») keeps a history of the work, day by day, and of the plan's quotas,
//!   past Claude Code's cleanup of its transcripts, and lays out a week or a month of it.
//! - [`task_queue`] keeps the tasks written ahead for a workspace, each started on the user's
//!   click only; [`alerts`] tells when an agent seems stuck or nears a limit, and changes nothing.

// First: `tr!`, `trn!` and `tr_key!` are then known to every module below.
#[macro_use]
pub mod i18n;

pub mod ai_tools;
pub mod alerts;
pub mod allow_rules;
pub mod answer;
pub mod api_keys;
pub mod bookmarks;
pub mod bug_report;
pub mod chat_tools;
pub mod checks;
pub mod claude_rules;
pub mod claude_settings;
pub mod client;
pub mod codex;
pub mod conversation;
pub mod conversation_search;
pub mod currency;
pub mod detect;
pub mod dictation;
pub mod editor_windows;
pub mod editors;
pub mod engine;
pub mod extension_windows;
pub mod follow_up;
pub mod git_state;
pub mod hook_event;
pub mod hosted;
pub mod http;
pub mod integration;
pub mod isolation;
pub mod launcher;
pub mod linear;
pub mod live_sessions;
pub mod model;
pub mod one_off;
pub mod paging;
pub mod palette;
pub mod paths;
pub mod permission_modes;
pub mod picker;
pub mod pins;
pub mod present;
pub mod pricing;
pub mod project_status;
pub mod protocol;
pub mod pull_requests;
pub mod recap;
pub mod reply_suggestion;
pub mod request_context;
pub mod review;
pub mod review_sheet;
pub mod secrets;
pub mod server;
pub mod session_accounts;
pub mod session_names;
pub mod session_tasks;
pub mod settings;
pub mod storage;
pub mod store;
pub mod summary;
pub mod tags;
pub mod task_owners;
pub mod task_queue;
pub mod terminals;
pub mod timeline;
pub mod tool_updates;
pub mod transcript;
pub mod transport;
pub mod uninstall;
pub mod usage;
pub mod usage_probe;
pub mod util;
pub mod wrap_up;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How often the apps look for a new version while « Mises à jour automatiques » is on, the
/// computer's sleep counted: Sparkle on the Mac, Tauri's updater on Windows and Linux. An hour,
/// the shortest Sparkle accepts.
pub const UPDATE_CHECK_INTERVAL_SECS: u64 = 60 * 60;
