//! « Renommer » and « Épingler » on a session, as Swift sees them. The work is in
//! `mirador_core::session_names` (Claude Code's names, written as Claude Code writes them),
//! `mirador_core::pins` and `mirador_core::bookmarks`; this file only crosses the bridge.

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

#[uniffi::export]
impl MiradorCore {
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
