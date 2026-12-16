//! « Rechercher dans la conversation » (⌘F) : the messages that hold some words, over the whole
//! conversation and not only the pages the thread has read. Case and accents do not count. The
//! user's messages, Claude's, and what the tools' rows show (a command, its description, a
//! path); not the tools' outputs, which the thread keeps folded.

use crate::conversation::ChatMessage;
use crate::util::fold;

/// A message that holds the words searched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    /// The thread's message.
    pub message_id: String,
    /// Messages from that one to the last, both counted: how many the thread must hold.
    pub messages_from_end: u64,
}

/// What a search found, in the order of the conversation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    /// `false` when the transcript was too long to be read from its start.
    pub complete: bool,
}

/// A message's words, folded once.
pub(super) struct IndexedText {
    message_id: String,
    /// The message's rank from where reading started.
    index: u64,
    folded: String,
}

impl IndexedText {
    pub(super) fn new(message: &ChatMessage, index: u64) -> Option<Self> {
        let folded = fold(&match (&message.tool_description, &message.tool_target) {
            (Some(description), Some(target)) => format!("{description}\n{target}"),
            _ => message.text.clone(),
        });
        (!folded.trim().is_empty()).then(|| Self {
            message_id: message.id.clone(),
            index,
            folded,
        })
    }
}

/// The messages holding `query`, out of `messages` decoded so far.
pub(super) fn find(texts: &[IndexedText], query: &str, messages: u64) -> Vec<SearchHit> {
    let query = fold(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    texts
        .iter()
        .filter(|text| text.folded.contains(&query))
        .map(|text| SearchHit {
            message_id: text.message_id.clone(),
            messages_from_end: messages.saturating_sub(text.index),
        })
        .collect()
}

/// The first message of the transcript's line `uuid`.
pub(super) fn place(texts: &[IndexedText], uuid: &str, messages: u64) -> Option<SearchHit> {
    texts
        .iter()
        .find(|text| crate::bookmarks::uuid_of(&text.message_id) == Some(uuid))
        .map(|text| SearchHit {
            message_id: text.message_id.clone(),
            messages_from_end: messages.saturating_sub(text.index),
        })
}
