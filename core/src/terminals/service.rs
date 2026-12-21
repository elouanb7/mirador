//! A session's terminals: those opened in its copy, whichever session did, or in its folder.

use super::{Size, TerminalStatus};
use crate::server::ServerHandle;
use std::path::Path;
use std::time::Duration;

impl ServerHandle {
    /// The terminals beside a session: the sessions of one copy, or of one folder, share theirs.
    /// Reads files: off the main thread.
    pub fn session_terminals(&self, session_id: &str) -> Vec<TerminalStatus> {
        let every = self.terminals().list();
        if every.is_empty() {
            return every;
        }
        let Some(folder) = self.session_folder(session_id) else {
            return Vec::new();
        };
        let copy = self.copy_holding(&folder);
        every
            .into_iter()
            .filter(|terminal| match &copy {
                Some(copy) => copy.contains(&terminal.folder),
                None => terminal.folder == folder,
            })
            .collect()
    }

    /// A new terminal in the folder the session works in; returns its id. On the user's click,
    /// off the main thread.
    pub fn open_session_terminal(&self, session_id: &str, size: Size) -> Result<String, String> {
        let folder = self
            .session_folder(session_id)
            .ok_or_else(|| tr!("Session introuvable.").to_string())?;
        self.terminals()
            .open(&folder, size)
            .map_err(|e| e.to_string())
    }

    /// What still runs in the terminals of `folder` (« pnpm dev »), and would stop with them.
    pub fn commands_running_in(&self, folder: &Path) -> Vec<String> {
        self.terminals()
            .list()
            .into_iter()
            .filter(|terminal| terminal.folder.starts_with(folder))
            .filter_map(|terminal| self.terminals().foreground(&terminal.id))
            .collect()
    }

    /// « Quitter et arrêter les sessions » : the sessions Mirador runs and the terminals, kept
    /// or not. Blocks until they are gone.
    pub fn stop_everything(&self, sessions: Duration, terminals: Duration) {
        std::thread::scope(|scope| {
            scope.spawn(|| self.terminals().close_everything(terminals));
            self.hosted().stop_all(sessions);
        });
    }

    /// Mirador quits: what a keeper holds goes on, the rest stops. Blocks until it is gone.
    pub fn let_go_of_kept(&self, sessions: Duration, terminals: Duration) {
        std::thread::scope(|scope| {
            scope.spawn(|| self.terminals().on_quit(terminals));
            self.hosted().on_quit(sessions);
        });
    }
}
