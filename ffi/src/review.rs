//! « À relire » read from Mirador, as Swift sees it. The rule is in `mirador_core::review`.

use super::{CoreError, MiradorCore, failed};

#[uniffi::export]
impl MiradorCore {
    /// The user opened the session's conversation (or its editor) from Mirador: « À relire »
    /// becomes « Au repos » until Claude does something new. Other states stay.
    pub fn mark_session_read(&self, session_id: String) -> Result<(), CoreError> {
        self.handle.mark_session_read(&session_id).map_err(failed)
    }
}
