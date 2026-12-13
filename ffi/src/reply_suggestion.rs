//! « Réponse proposée » as Swift and the Windows and Linux app see it: the reply to offer in the
//! chat's field, and the setting's words. The work is in `mirador_core::reply_suggestion`; this
//! file only crosses the bridge.

use super::MiradorCore;
use mirador_core::http::UreqClient;
use mirador_core::reply_suggestion::{MESSAGES_READ, ReplySuggester, SETTING_TITLE};
use std::sync::{Arc, OnceLock};

/// One per process, like the core it serves.
static SUGGESTER: OnceLock<Arc<ReplySuggester>> = OnceLock::new();

/// « Réglages › Choix du projet › Réponse proposée ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReplySuggestionSettingView {
    /// « Réponse proposée ».
    pub title: String,
    /// What it does, and what is sent where with the keys saved (or which key is missing).
    pub detail: String,
    /// A TypeSafe or Anthropic key is saved: the suggestion can work.
    pub available: bool,
}

#[uniffi::export]
impl MiradorCore {
    /// The reply to offer in the chat's field for a session: when « Réponse proposée » is on,
    /// Claude's turn is over, its last message ends with « Fait / À valider / Suite » and the
    /// user has not written since; `None` otherwise. Asks Jev and Claude Haiku once per Claude
    /// message (2 s and 5 s at most), then answers from memory. Reads the transcript and waits
    /// on the network: call it off the main thread.
    pub fn reply_suggestion(&self, session_id: String) -> Option<String> {
        let settings = self.handle.app_settings().ok()?;
        if !settings.suggest_replies {
            return None;
        }
        let state = self.handle.snapshot().ok()?.session(&session_id)?.state;
        let messages = self
            .handle
            .conversation_messages(&session_id, MESSAGES_READ)
            .ok()?;
        self.reply_suggester()
            .suggestion(&session_id, state, &messages)
    }

    /// « Réponse proposée » in Réglages: its name, what is sent where, whether a key is saved.
    /// No network, no keychain.
    pub fn reply_suggestion_setting(&self) -> ReplySuggestionSettingView {
        let (detail, available) = self.reply_suggester().setting();
        ReplySuggestionSettingView {
            title: mirador_core::i18n::translate(SETTING_TITLE),
            detail,
            available,
        }
    }
}

impl MiradorCore {
    fn reply_suggester(&self) -> Arc<ReplySuggester> {
        SUGGESTER
            .get_or_init(|| {
                Arc::new(ReplySuggester::new(
                    Arc::new(UreqClient::default()),
                    self.api_key_service(),
                ))
            })
            .clone()
    }
}
