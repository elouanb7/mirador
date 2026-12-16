//! « Renommer », « Épingler » and « Signets » on a session, as Swift sees them. The work is in
//! `mirador_core::session_names` (Claude Code's names, written as Claude Code writes them),
//! `mirador_core::pins` and `mirador_core::bookmarks`; this file only crosses the bridge.

use super::chat_tools::ConversationHit;
use super::{CoreError, MiradorCore, failed};
use mirador_core::conversation::untitled;
use mirador_core::model::Session;
use mirador_core::util::first_line;

/// A title on one line, as the lists show it.
const TITLE_CHARS: usize = 80;

/// The session's name alone (the snapshot carries Claude Code's): one line, or « Session sans
/// titre ».
pub(crate) fn shown_title(session: &Session) -> String {
    session
        .title
        .as_deref()
        .map(|t| first_line(t, TITLE_CHARS))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| untitled().to_string())
}

/// An answer of Claude's, or a whole conversation, the user bookmarked.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BookmarkView {
    pub session_id: String,
    /// The conversation's name.
    pub title: String,
    /// The transcript's line of the answer: its message's `id` in the thread starts with it.
    pub uuid: String,
    /// The start of the answer, one line; empty when the conversation no longer holds it.
    pub excerpt: String,
    /// When the answer was written (else when the bookmark was set), in milliseconds.
    pub at: i64,
    /// Set in Claude Code: taken off there, not here.
    pub from_claude_code: bool,
    /// The conversation itself is bookmarked: `uuid` and `excerpt` are empty.
    #[uniffi(default = false)]
    pub whole_conversation: bool,
}

#[uniffi::export]
impl MiradorCore {
    /// « Signets » : every bookmarked answer, Mirador's and Claude Code's, the latest set
    /// first. May read transcripts: call it off the main thread.
    pub fn bookmarks(&self) -> Result<Vec<BookmarkView>, CoreError> {
        Ok(self
            .handle
            .bookmarks()
            .map_err(failed)?
            .into_iter()
            .map(|b| BookmarkView {
                session_id: b.session_id,
                title: b.title,
                at: b.bookmark.written_at.unwrap_or(b.bookmark.added_at),
                whole_conversation: b.bookmark.is_of_conversation(),
                uuid: b.bookmark.uuid,
                excerpt: b.excerpt,
                from_claude_code: b.from_claude_code,
            })
            .collect())
    }

    /// « Mettre un signet » (`true`) or « Retirer le signet » (`false`) on an answer of
    /// Claude's, by its message's `id`. Reads its transcript: call it off the main thread. The
    /// listener is told.
    pub fn set_bookmark(
        &self,
        session_id: String,
        message_id: String,
        bookmarked: bool,
    ) -> Result<(), CoreError> {
        self.handle
            .set_bookmark(&session_id, &message_id, bookmarked)
            .map_err(failed)
    }

    /// « Ajouter la conversation aux signets » (`true`) or « Retirer la conversation des
    /// signets » (`false`): Mirador's own. The listener is told.
    pub fn set_conversation_bookmark(
        &self,
        session_id: String,
        bookmarked: bool,
    ) -> Result<(), CoreError> {
        self.handle
            .set_conversation_bookmark(&session_id, bookmarked)
            .map_err(failed)
    }

    /// Where the thread shows a bookmarked answer (its line's `uuid`); `None` when the
    /// conversation no longer holds it. Reads the transcript: call it off the main thread.
    pub fn bookmark_place(
        &self,
        session_id: String,
        uuid: String,
    ) -> Result<Option<ConversationHit>, CoreError> {
        Ok(self
            .handle
            .bookmark_place(&session_id, &uuid)
            .map_err(failed)?
            .map(|hit| ConversationHit {
                message_id: hit.message_id,
                messages_from_end: hit.messages_from_end,
            }))
    }

    /// « Renommer… » : the name (spaces around taken off, 200 characters at most, never empty)
    /// goes into the session's transcript as Claude Code's extension writes it, so Claude Code
    /// shows it too. Returns the name as written. The listener is told.
    pub fn rename_session(&self, session_id: String, name: String) -> Result<String, CoreError> {
        self.handle
            .rename_session(&session_id, &name)
            .map_err(failed)
    }

    /// « Épingler » (`true`) or « Retirer l’épingle » (`false`): Mirador's own, kept in its
    /// base. A pinned session stays listed past the 7 days. The listener is told.
    pub fn set_session_pinned(&self, session_id: String, pinned: bool) -> Result<(), CoreError> {
        self.handle
            .set_session_pinned(&session_id, pinned)
            .map_err(failed)
    }
}
