//! « Terminal » : the shells the user opens beside a session, as Swift sees them (the Windows
//! and Linux app gets the same calls). The work is in `mirador_core::terminals`; the interface
//! draws the output and sends the keys, nothing else writes there.

use super::{CoreError, MiradorCore, failed};
use mirador_core::terminals::{CLOSE_GRACE, Output, Size, TerminalStatus};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

/// Told that a terminal wrote something, once until `terminal_output` reads it. Called from any
/// thread.
#[uniffi::export(with_foreign)]
pub trait TerminalListener: Send + Sync {
    fn terminal_wrote(&self, id: String);
}

/// A terminal beside a session.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SessionTerminalView {
    pub id: String,
    /// The folder it opened in.
    pub folder: String,
    /// What runs in it (« pnpm dev »); `None` at the prompt.
    pub command: Option<String>,
    /// False for a shell that ended at once: its last words stay to be read.
    pub is_running: bool,
}

/// What a view has to draw after what it drew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOutput {
    pub bytes: Vec<u8>,
    /// Where to ask from next time.
    pub next: u64,
    /// What follows does not join what the view shows: it starts over.
    pub starts_over: bool,
}

impl From<Output> for TerminalOutput {
    fn from(output: Output) -> Self {
        Self {
            bytes: output.bytes,
            next: output.next,
            starts_over: output.skipped,
        }
    }
}

#[uniffi::export]
impl MiradorCore {
    pub fn set_terminal_listener(&self, listener: Arc<dyn TerminalListener>) {
        self.handle
            .terminals()
            .set_output_listener(Arc::new(move |id: &str| {
                listener.terminal_wrote(id.to_string())
            }));
    }

    /// Changes each time a terminal opens or ends: what a list was read for.
    pub fn terminals_revision(&self) -> u64 {
        self.handle.terminals().revision()
    }

    /// The terminals beside a session, the oldest first: the sessions of one copy, or of one
    /// folder, share theirs. Asks the system what runs in each: off the main thread.
    pub fn session_terminals(&self, session_id: String) -> Vec<SessionTerminalView> {
        self.handle
            .session_terminals(&session_id)
            .into_iter()
            .map(|status| self.terminal_view(status))
            .collect()
    }

    /// « Terminal » : the user's shell in the session's folder; returns its id. Off the main
    /// thread (the login environment is read the first time).
    pub fn open_session_terminal(
        &self,
        session_id: String,
        rows: u16,
        cols: u16,
    ) -> Result<String, CoreError> {
        self.handle
            .open_session_terminal(&session_id, Size { rows, cols })
            .map_err(failed)
    }

    /// What a terminal wrote after `from`; all that is kept of it when `None`.
    pub fn terminal_output(&self, id: String, from: Option<u64>) -> Option<TerminalOutput> {
        self.handle.terminals().read(&id, from).ok().map(Into::into)
    }

    /// The keys the user typed. In order, off the main thread: a program that reads slowly
    /// makes it wait.
    pub fn write_terminal(&self, id: String, bytes: Vec<u8>) -> Result<(), CoreError> {
        self.handle
            .terminals()
            .write(&id, &bytes)
            .map_err(|e| failed(e.to_string()))
    }

    /// The view has another size. Off the main thread.
    pub fn resize_terminal(&self, id: String, rows: u16, cols: u16) -> Result<(), CoreError> {
        self.handle
            .terminals()
            .resize(&id, Size { rows, cols })
            .map_err(|e| failed(e.to_string()))
    }

    /// Closes the terminal and stops what runs in it. A few seconds at most: off the main
    /// thread.
    pub fn close_terminal(&self, id: String) -> Result<(), CoreError> {
        self.handle
            .terminals()
            .close(&id, CLOSE_GRACE)
            .map_err(|e| failed(e.to_string()))
    }

    /// What runs in the terminals of `folder` and would stop with them (« Supprimer la copie »
    /// closes them). Off the main thread.
    pub fn commands_running_in(&self, folder: String) -> Vec<String> {
        self.handle.commands_running_in(Path::new(&folder))
    }
}

impl MiradorCore {
    fn terminal_view(&self, status: TerminalStatus) -> SessionTerminalView {
        SessionTerminalView {
            command: self.handle.terminals().foreground(&status.id),
            folder: status.folder.display().to_string(),
            id: status.id,
            is_running: status.is_running,
        }
    }
}
