//! Codex (OpenAI), beside Claude Code: its sessions, read only.
//!
//! Codex keeps each session (a « thread ») in a file of its folder (`$CODEX_HOME`, else
//! `~/.codex`): `sessions/<year>/<month>/<day>/rollout-<start>-<thread id>.jsonl`, one JSON
//! record per line, the command line and the editor extension alike. Read from its source at
//! version 0.178.0; its documentation says the format may change, so reading is as tolerant as
//! for Claude Code's transcripts: a record that does not read as expected is left out.
//!
//! - [`rollout`] decodes the records and translates them into the lines every reader of a
//!   conversation knows (`transcript::format`).
//! - [`scan`] lists the recent sessions and what each says: folder, title, state, activity.
//! - [`tokens`] reads the tokens Codex counts, for `transcript::tokens`.
//!
//! Nothing here writes to Codex's folder, takes one of its locks or starts it. Without the
//! folder, looking for it is all it costs.
//!
//! What a file does not tell: that Codex waits for an approval (it never writes it). Such a
//! session reads as running, then at rest.

pub mod rollout;
#[cfg(test)]
pub(crate) mod samples;
pub mod scan;
pub mod tokens;

use std::path::{Path, PathBuf};

/// Where Codex moves the file of a session the user archives.
const ARCHIVED: &str = "archived_sessions";

/// Codex's folder: `$CODEX_HOME`, else `~/.codex`.
pub fn home() -> PathBuf {
    match std::env::var_os("CODEX_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => home_in(&crate::paths::home()),
    }
}

/// Codex's folder of the user whose home is `home`.
pub fn home_in(home: &Path) -> PathBuf {
    home.join(".codex")
}

/// Where a session's file went once the user archived it in Codex; `None` when it is not there.
pub fn archived(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    // `<codex home>/sessions/<year>/<month>/<day>/<file>`.
    let home = path.ancestors().nth(5)?;
    Some(home.join(ARCHIVED).join(name)).filter(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archived_session_is_found_where_codex_moved_it() {
        let dir = tempfile::tempdir().unwrap();
        let home = home_in(dir.path());
        let name = "rollout-2026-12-16T10-00-00-0199aaaa-0000-7000-8000-000000000001.jsonl";
        let path = home.join("sessions/2026/12/16").join(name);
        assert_eq!(archived(&path), None);
        let kept = home.join("archived_sessions").join(name);
        std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
        std::fs::write(&kept, "").unwrap();
        assert_eq!(archived(&path), Some(kept));
    }
}
