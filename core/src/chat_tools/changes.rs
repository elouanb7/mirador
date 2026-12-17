//! « Modifications » : the files Claude changed in a conversation, each with the lines added and
//! removed, and their total for the header (« +2,8 k −217 »), as Claude Code's own panel shows
//! them. Built from what [`super::links`] decodes of the transcript.
//!
//! Counted: the edits and writes whose result came back without an error (one waiting for a
//! permission, or refused, changed nothing). Not counted: what a command changed (the
//! transcript does not tell), a sub-agent's edits (in a transcript of their own), and the
//! temporary files Claude writes for itself.

use std::path::Path;

/// A file Claude changed.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangedFile {
    /// Relative to the session's folder, else `~/…`.
    pub name: String,
    /// The full path.
    pub path: String,
    /// Claude made it in this conversation.
    pub created: bool,
    /// « Créé », « Modifié », « Modifié 3 fois ».
    pub label: String,
    /// Edits and writes.
    pub edits: u32,
    /// Lines added and removed, edit after edit (a line changed twice counts twice).
    pub added: u32,
    pub removed: u32,
    /// The latest change: milliseconds (0 when the transcript does not tell), « 17:52 ».
    pub at: i64,
    pub time: String,
    /// The latest change's message in the thread, and how many messages from it to the last,
    /// both counted.
    pub message_id: String,
    pub messages_from_end: u64,
}

/// The files changed in a conversation, the latest changed first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConversationChanges {
    pub files: Vec<ChangedFile>,
    pub added: u32,
    pub removed: u32,
    /// `false` when the transcript was too long to be read from its start.
    pub complete: bool,
}

/// One change of a file, in the order of the conversation.
pub(super) struct Change<'a> {
    pub name: &'a str,
    pub path: &'a str,
    pub created: bool,
    pub added: u32,
    pub removed: u32,
    pub at: i64,
    pub message_id: &'a str,
    pub messages_from_end: u64,
}

/// The changes by file.
pub(super) fn by_file<'a>(changes: impl Iterator<Item = Change<'a>>) -> Vec<ChangedFile> {
    let mut files: Vec<ChangedFile> = Vec::new();
    for change in changes.filter(|c| !is_temporary(c.path)) {
        // Moved to the end as it changes again: the latest comes last, until the reversal.
        let mut file = match files.iter().position(|f| f.path == change.path) {
            Some(index) => files.remove(index),
            None => ChangedFile {
                name: change.name.to_string(),
                path: change.path.to_string(),
                created: change.created,
                label: String::new(),
                edits: 0,
                added: 0,
                removed: 0,
                at: 0,
                time: String::new(),
                message_id: String::new(),
                messages_from_end: 0,
            },
        };
        file.edits += 1;
        file.added += change.added;
        file.removed += change.removed;
        file.at = change.at;
        file.message_id = change.message_id.to_string();
        file.messages_from_end = change.messages_from_end;
        files.push(file);
    }
    files.reverse();
    for file in &mut files {
        file.label = label(file.created, file.edits);
        if file.at > 0 {
            file.time = crate::present::clock(file.at);
        }
    }
    files
}

fn label(created: bool, edits: u32) -> String {
    match (created, edits) {
        (true, _) => tr!("Créé").to_string(),
        (false, 1) => tr!("Modifié").to_string(),
        (false, edits) => tr!("Modifié {0} fois", edits),
    }
}

/// A file of the system's temporary folder: Claude's scratch work, not the project's.
pub(crate) fn is_temporary(path: &str) -> bool {
    let path = Path::new(path);
    path.starts_with(std::env::temp_dir())
        || [
            "/tmp",
            "/private/tmp",
            "/var/folders",
            "/private/var/folders",
        ]
        .iter()
        .any(|folder| path.starts_with(folder))
}
