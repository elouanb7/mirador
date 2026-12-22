//! « Continuer dans Mirador » : a conversation of the editor goes on in a terminal Mirador
//! owns (`claude --resume <id>`, the real interactive Claude Code), so the user follows and
//! writes it from the chat without the editor's window.
//!
//! A conversation is run by one process at a time: two would write the same transcript and mix
//! it up (Claude Code says so itself). So:
//! - The editor's tab holding it is asked to leave first, only when Claude neither works nor
//!   waits there (`SIGTERM`, as when the window closes; never the hard way). A terminal or
//!   another program holding it is left alone: the user closes it.
//! - Once Mirador runs it, another process that opens it (the editor's « Open here anyway »)
//!   wins: Mirador lets its own go ([`taken_elsewhere`]).

use crate::live_sessions::LiveSession;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TakeoverError {
    #[error(
        "{}",
        tr!("Claude travaille ou attend une réponse sur cette conversation dans l’éditeur : elle pourra passer dans Mirador une fois son tour fini.")
    )]
    Working,
    #[error(
        "{}",
        tr!("Cette conversation est ouverte dans un terminal : elle pourra passer dans Mirador une fois ce Claude Code quitté.")
    )]
    InTerminal,
    #[error(
        "{}",
        tr!("Cette conversation tourne dans un autre programme : elle pourra passer dans Mirador une fois celui-ci fermé.")
    )]
    Elsewhere,
    #[error(
        "{}",
        tr!("L’éditeur n’a pas lâché la conversation : rien n’a été lancé dans Mirador.")
    )]
    NotReleased,
    #[error(
        "{}",
        tr!("Sur ce système, la conversation doit d’abord être fermée dans l’éditeur.")
    )]
    Unsupported,
}

/// The processes to ask to leave before Mirador resumes the conversation (the editor's idle
/// tabs), or why it cannot be taken now.
pub fn to_release(holders: &[LiveSession]) -> Result<Vec<u32>, TakeoverError> {
    if let Some(other) = holders
        .iter()
        .find(|h| !h.in_editor() || !h.is_interactive())
    {
        return Err(
            if other.entrypoint.as_deref() == Some("cli") && other.is_interactive() {
                TakeoverError::InTerminal
            } else {
                TakeoverError::Elsewhere
            },
        );
    }
    if holders.iter().any(|h| !h.is_idle()) {
        return Err(TakeoverError::Working);
    }
    if !holders.is_empty() && !cfg!(unix) {
        return Err(TakeoverError::Unsupported);
    }
    Ok(holders.iter().map(|h| h.pid).collect())
}

/// Another process opened a conversation Mirador runs (the editor's « Open here anyway », a
/// terminal's `claude --resume`): Mirador lets its own go, so the conversation is never run in
/// two places.
pub fn taken_elsewhere(holders: &[LiveSession]) -> bool {
    !holders.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holder(pid: u32, entrypoint: &str, kind: &str, status: &str) -> LiveSession {
        LiveSession {
            pid,
            session_id: "s".into(),
            cwd: None,
            kind: Some(kind.into()),
            entrypoint: Some(entrypoint.into()),
            status: Some(status.into()),
            started_at: None,
        }
    }

    #[test]
    fn only_an_idle_editor_tab_is_asked_to_leave() {
        assert_eq!(to_release(&[]), Ok(vec![]));
        let idle = holder(7, "claude-vscode", "interactive", "idle");
        if cfg!(unix) {
            assert_eq!(to_release(std::slice::from_ref(&idle)), Ok(vec![7]));
        } else {
            assert_eq!(
                to_release(std::slice::from_ref(&idle)),
                Err(TakeoverError::Unsupported)
            );
        }
        for status in ["busy", "waiting", "shell", ""] {
            assert_eq!(
                to_release(&[
                    idle.clone(),
                    holder(8, "claude-vscode", "interactive", status)
                ]),
                Err(TakeoverError::Working),
                "{status}"
            );
        }
        assert_eq!(
            to_release(&[holder(9, "cli", "interactive", "idle")]),
            Err(TakeoverError::InTerminal)
        );
        assert_eq!(
            to_release(&[
                idle.clone(),
                holder(9, "claude-desktop", "interactive", "idle")
            ]),
            Err(TakeoverError::Elsewhere)
        );
        assert_eq!(
            to_release(&[holder(9, "claude-vscode", "bg", "idle")]),
            Err(TakeoverError::Elsewhere)
        );
        assert!(taken_elsewhere(&[idle]));
        assert!(!taken_elsewhere(&[]));
    }
}
