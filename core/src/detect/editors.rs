//! Cursor and VS Code: the "Open Recent" list and the workspaces the editor has stored.
//!
//! The editor keeps `state.vscdb` open, so it is copied to a temporary folder before reading.
//! Nothing is ever written there.

use super::{Sighting, SightingKind};
use crate::util::mtime_ms;
use rusqlite::{Connection, OpenFlags, OptionalExtension, types::Value as SqlValue};
use serde_json::Value;
use std::path::{Path, PathBuf};

const RECENTS_KEY: &str = "history.recentlyOpenedPathsList";

/// The folders of the VS Code family's editors: `<config dir>/Cursor`, `<config dir>/Code`,
/// `<config dir>/Windsurf`… (`~/Library/Application Support` on macOS, `%APPDATA%` on Windows,
/// `~/.config` on Linux), for the editors found on this machine.
pub fn default_editors() -> Vec<(String, PathBuf)> {
    crate::editors::installed_vscode_family(&crate::paths::home())
        .into_iter()
        .filter_map(|e| Some((e.id.clone(), e.data_path()?)))
        .collect()
}

pub fn sightings(source: &str, editor_dir: &Path) -> Vec<Sighting> {
    let user = editor_dir.join("User");
    let mut out: Vec<Sighting> = read_recents(&user.join("globalStorage/state.vscdb"))
        .into_iter()
        .enumerate()
        .map(|(rank, (kind, path))| Sighting {
            path,
            kind,
            source: source.to_string(),
            seen_at: None,
            editor_rank: Some(rank),
        })
        .collect();
    out.extend(workspace_storage(source, &user.join("workspaceStorage")));
    out
}

/// Folders and `.code-workspace` files of "Open Recent", most recent first. Single files and
/// remote entries are left out.
pub fn read_recents(db: &Path) -> Vec<(SightingKind, PathBuf)> {
    read_item(db, RECENTS_KEY)
        .map(|json| parse_recents(&json))
        .unwrap_or_default()
}

pub fn parse_recents(json: &str) -> Vec<(SightingKind, PathBuf)> {
    let Ok(value) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Some(entries) = value.get("entries").and_then(Value::as_array) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|e| {
            if let Some(uri) = e.get("folderUri").and_then(Value::as_str) {
                return file_uri_to_path(uri).map(|p| (SightingKind::Folder, p));
            }
            let config = e.get("workspace")?.get("configPath")?.as_str()?;
            file_uri_to_path(config).map(|p| (SightingKind::CodeWorkspace, p))
        })
        .collect()
}

/// `User/workspaceStorage/<hash>/workspace.json` names a folder or a `.code-workspace`; the
/// modification date of its `state.vscdb` tells when it was last used.
fn workspace_storage(source: &str, dir: &Path) -> Vec<Sighting> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let slot = entry.path();
            let json: Value =
                serde_json::from_str(&std::fs::read_to_string(slot.join("workspace.json")).ok()?)
                    .ok()?;
            let (kind, uri) = if let Some(uri) = json.get("folder").and_then(Value::as_str) {
                (SightingKind::Folder, uri)
            } else {
                (
                    SightingKind::CodeWorkspace,
                    json.get("workspace")?.as_str()?,
                )
            };
            Some(Sighting {
                path: file_uri_to_path(uri)?,
                kind,
                source: source.to_string(),
                seen_at: mtime_ms(&slot.join("state.vscdb")).or_else(|| mtime_ms(&slot)),
                editor_rank: None,
            })
        })
        .collect()
}

/// Reads one key of the editor's `ItemTable`, from a copy of the database.
fn read_item(db: &Path, key: &str) -> Option<String> {
    if !db.is_file() {
        return None;
    }
    let copy_dir = tempfile::tempdir().ok()?;
    let copy = copy_dir.path().join("state.vscdb");
    std::fs::copy(db, &copy).ok()?;
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{suffix}", db.display()));
        if side.exists() {
            let _ = std::fs::copy(&side, format!("{}{suffix}", copy.display()));
        }
    }
    let conn = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_WRITE).ok()?;
    let value: Option<SqlValue> = conn
        .query_row("SELECT value FROM ItemTable WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()
        .ok()?;
    match value? {
        SqlValue::Text(text) => Some(text),
        SqlValue::Blob(bytes) => String::from_utf8(bytes).ok(),
        _ => None,
    }
}

fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let url = url::Url::parse(uri).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The editor writes Windows folders as `file:///c%3A/…`: a URI without a drive letter is
    /// no path there.
    #[cfg(windows)]
    const HOME_URI: &str = "file:///c%3A/Users/me";
    #[cfg(not(windows))]
    const HOME_URI: &str = "file:///Users/me";

    #[test]
    fn parses_folders_workspaces_and_skips_the_rest() {
        let json = r#"{"entries": [
            {"folderUri": "{home}/Code/app%20one"},
            {"workspace": {"id": "x", "configPath": "{home}/Code/w.code-workspace"}, "label": "W"},
            {"fileUri": "{home}/notes.md"},
            {"folderUri": "vscode-remote://ssh-remote+host/srv/app"}
        ]}"#
        .replace("{home}", HOME_URI);
        let parsed = parse_recents(&json);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, SightingKind::Folder);
        assert!(parsed[0].1.ends_with("app one"));
        assert_eq!(parsed[1].0, SightingKind::CodeWorkspace);
    }

    #[test]
    fn reads_recents_from_a_copy_of_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let editor = dir.path().join("Cursor");
        let global = editor.join("User/globalStorage");
        std::fs::create_dir_all(&global).unwrap();
        let conn = Connection::open(global.join("state.vscdb")).unwrap();
        conn.execute_batch(
            "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)",
        )
        .unwrap();
        let folder = dir.path().join("project");
        let uri = url::Url::from_directory_path(&folder).unwrap();
        let value = format!(r#"{{"entries": [{{"folderUri": "{uri}"}}]}}"#);
        conn.execute(
            "INSERT INTO ItemTable VALUES (?1, ?2)",
            rusqlite::params![RECENTS_KEY, value.as_bytes()],
        )
        .unwrap();

        let slot = editor.join("User/workspaceStorage/abc");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(
            slot.join("workspace.json"),
            format!(r#"{{"folder": "{uri}"}}"#),
        )
        .unwrap();

        let found = sightings("cursor", &editor);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].editor_rank, Some(0));
        assert!(found[1].seen_at.is_some());
        assert!(found.iter().all(|s| s.path.ends_with("project")));
    }
}
