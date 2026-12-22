//! The chat (⌘K) at the level of Claude Code's own panel, what does not depend on the screen:
//!
//! - [`links`]: « Liens et fichiers », every link and file of a conversation, read from its
//!   transcript, in the order they were sent, with who sent them and what happened to them.
//! - [`files`]: the workspace's files for `@`, as git sees them (`.gitignore` respected), with a
//!   fuzzy filter.
//! - [`commands`]: the `/` commands: the extension's built-in ones, the user's and the
//!   project's commands and skills.
//! - [`compose`]: models and efforts, what each way of sending can carry, and the message as
//!   Claude Code receives it (mentions, files and images copied into the project).
//! - [`changes`]: « Modifications », the files Claude changed, with the lines added and removed.
//! - [`search`]: « Rechercher dans la conversation », over the whole transcript.
//! - [`launched`]: a request launched from the chat, until its session appears.

pub mod changes;
pub mod commands;
pub mod compose;
pub mod files;
pub mod images;
pub mod launched;
pub mod links;
pub mod search;

use std::path::{Path, PathBuf};

/// Where a chat message goes: a new session (in a workspace, through the extension's link,
/// pre-filled and sent by the user from the editor), or a follow-up typed into a session open
/// in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    NewSession,
    FollowUp,
}

/// The extension a new session or a follow-up goes through is the one the docs describe for
/// VS Code and its forks (Cursor): https://code.claude.com/docs/en/vs-code.
pub const EXTENSION_DOCS: &str = "https://code.claude.com/docs/en/vs-code";

/// `path` inside `folder`: its path relative to it, with `/` separators.
pub(crate) fn relative_to(path: &Path, folder: &Path) -> Option<String> {
    let rest = path.strip_prefix(folder).ok()?;
    let parts: Vec<String> = rest
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The folder as the system resolves it (symbolic links, `/private/tmp`), else as given.
pub(crate) fn resolved(path: &Path) -> PathBuf {
    crate::paths::canonical(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Image files Claude Code reads as images.
pub fn is_image_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    [
        ".png", ".jpg", ".jpeg", ".gif", ".webp", ".heic", ".bmp", ".tiff",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}
