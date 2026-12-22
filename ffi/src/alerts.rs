//! The alerts (an agent that seems stuck, a limit close), as Swift sees them. The work is in
//! `mirador_core::alerts`; this file only crosses the bridge.

use super::{CoreError, MiradorCore, failed};
use mirador_core::alerts::Dismissal;
use mirador_core::util::now_ms;
use serde::{Deserialize, Serialize};

/// Something worth a look. It informs only: nothing was interrupted or sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct AlertView {
    /// `None`: the plan's use, no session's alone.
    pub session_id: Option<String>,
    /// What tells it from the others, with `since`; handed back by « Ignorer ».
    pub kind: String,
    /// Milliseconds.
    pub since: i64,
    /// What was seen, in one sentence.
    pub sentence: String,
}

#[uniffi::export]
impl MiradorCore {
    /// What stands out now, the sessions' first, without what was dismissed. Reads no
    /// transcript: quick.
    pub fn alerts(&self) -> Result<Vec<AlertView>, CoreError> {
        let now = now_ms();
        Ok(self
            .handle
            .alerts()
            .map_err(failed)?
            .into_iter()
            .map(|alert| AlertView {
                sentence: alert.sentence(now),
                kind: alert.kind.as_str().to_string(),
                since: alert.since,
                session_id: alert.session_id,
            })
            .collect())
    }

    /// « Ignorer » : this alert no longer shows, even if it goes on.
    pub fn dismiss_alert(&self, alert: AlertView) -> Result<(), CoreError> {
        self.handle
            .dismiss_alert(&Dismissal {
                session_id: alert.session_id.unwrap_or_default(),
                kind: alert.kind,
                since: alert.since,
            })
            .map_err(failed)
    }
}
