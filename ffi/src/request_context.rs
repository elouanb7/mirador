//! The context of a request (what Claude wrote just before it), as Swift sees it. The work is
//! in `mirador_core::request_context`; this file only crosses the bridge.

use super::MiradorCore;
use mirador_core::request_context::{CONTEXT_MESSAGES, context_of};

#[uniffi::export]
impl MiradorCore {
    /// What Claude wrote in the turn that led to the request received at `received_at` (ms),
    /// Markdown, oldest first; `None` when Claude wrote nothing or the transcript is unreadable.
    /// Reads files: call it off the main thread.
    pub fn request_context(&self, session_id: String, received_at: i64) -> Option<String> {
        let messages = self
            .handle
            .conversation_messages(&session_id, CONTEXT_MESSAGES)
            .ok()?;
        context_of(&messages, received_at)
    }
}
