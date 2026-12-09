//! Claude Code's bookmarks, read only: a session where the user bookmarked at least one of
//! Claude's answers (« Bookmark response » in the editor) carries a mark in Mirador.
//!
//! The editor's extension keeps them per session in the editor's user folder:
//! `<User>/globalStorage/anthropic.claude-code/session-bookmarks/<session id>.json`, written as
//! `{"updatedAt": <ms>, "projects"?: "…", "bookmarks": [{"uuid": "…", "addedAt": <ms>,
//! "writtenAt"?: <ms>}]}` and removed when its last bookmark goes. Mirador reads them as the
//! extension does (at most 1 MB, never through a link, an entry without its `uuid` or its
//! `addedAt` skipped) and never writes there.
//!
//! The user folder of a VS Code editor (`Cursor`, `Code`…): `~/Library/Application
//! Support/<name>/User` on macOS, `%APPDATA%\<name>\User` on Windows, `~/.config/<name>/User`
//! on Linux.

use crate::editors::{Editor, Family};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The extension refuses a bookmarks file larger than this.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// A bookmark's `uuid`, as the extension checks it.
const MAX_UUID_CHARS: usize = 128;

/// The editor's configuration folder for the current system, under the home folder.
fn config_dir(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"))
    }
}

/// `<config>/<data_dir>/User`: a VS Code editor's user folder (`data_dir`: `Cursor`, `Code`).
pub fn editor_user_dir(home: &Path, data_dir: &str) -> PathBuf {
    config_dir(home).join(data_dir).join("User")
}

/// Where the extension keeps the bookmarks in a user folder.
pub fn bookmarks_dir(user_dir: &Path) -> PathBuf {
    user_dir
        .join("globalStorage")
        .join("anthropic.claude-code")
        .join("session-bookmarks")
}

/// The bookmarks folders of these editors (the VS Code ones), each once.
pub fn dirs(home: &Path, editors: &[Editor]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for editor in editors.iter().filter(|e| e.family == Family::VsCode) {
        let Some(data_dir) = editor.data_dir.as_deref().filter(|d| !d.is_empty()) else {
            continue;
        };
        let dir = bookmarks_dir(&editor_user_dir(home, data_dir));
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// A session's file holds at least one bookmark, as the extension reads it.
pub fn has_bookmarks(text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    if !value.get("updatedAt").is_some_and(Value::is_number) {
        return false;
    }
    value
        .get("bookmarks")
        .and_then(Value::as_array)
        .is_some_and(|list| {
            list.iter().any(|entry| {
                let uuid = entry.get("uuid").and_then(Value::as_str).unwrap_or("");
                !uuid.is_empty()
                    && uuid.chars().count() <= MAX_UUID_CHARS
                    && entry.get("addedAt").is_some_and(Value::is_number)
            })
        })
}

/// The session a file is about: `<session id>.json`.
fn session_of(path: &Path) -> Option<String> {
    if path.extension()? != "json" {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    (!stem.is_empty()
        && stem.len() <= 128
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then(|| stem.to_string())
}

/// Reads the bookmarks folders again; a file is read only when it changed.
#[derive(Debug, Default)]
pub struct BookmarkReader {
    /// Each file as last read: its date, its size, whether it holds a bookmark.
    files: HashMap<PathBuf, (Option<SystemTime>, u64, bool)>,
}

impl BookmarkReader {
    /// The sessions with at least one bookmark in `dirs`.
    pub fn read(&mut self, dirs: &[PathBuf]) -> BTreeSet<String> {
        let mut marked = BTreeSet::new();
        let mut seen = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(session_id) = session_of(&path) else {
                    continue;
                };
                // `symlink_metadata`: a link is no bookmarks file.
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
                    continue;
                }
                let stamp = (meta.modified().ok(), meta.len());
                let known = self
                    .files
                    .get(&path)
                    .filter(|(at, size, _)| (*at, *size) == stamp)
                    .map(|(_, _, marked)| *marked);
                let has = known.unwrap_or_else(|| {
                    std::fs::read_to_string(&path).is_ok_and(|text| has_bookmarks(&text))
                });
                self.files.insert(path.clone(), (stamp.0, stamp.1, has));
                seen.push(path);
                if has {
                    marked.insert(session_id);
                }
            }
        }
        self.files.retain(|path, _| seen.contains(path));
        marked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_user_folder_is_the_systems() {
        let home = Path::new("/home/u");
        let dir = editor_user_dir(home, "Cursor");
        if cfg!(target_os = "macos") {
            assert_eq!(
                dir,
                PathBuf::from("/home/u/Library/Application Support/Cursor/User")
            );
        } else if cfg!(target_os = "linux") && std::env::var_os("XDG_CONFIG_HOME").is_none() {
            assert_eq!(dir, PathBuf::from("/home/u/.config/Cursor/User"));
        }
        assert!(dir.ends_with("Cursor/User"));
        assert!(
            bookmarks_dir(&dir)
                .ends_with("User/globalStorage/anthropic.claude-code/session-bookmarks")
        );
    }

    #[test]
    fn only_the_vscode_editors_have_a_folder() {
        let home = Path::new("/home/u");
        let editors: Vec<Editor> = ["cursor", "vscode", "cursor", "iterm"]
            .iter()
            .filter_map(|id| crate::editors::known(id))
            .collect();
        let found = dirs(home, &editors);
        assert_eq!(found.len(), 2);
        assert!(found[0].to_string_lossy().contains("Cursor"));
        assert!(found[1].to_string_lossy().contains("Code"));
    }

    #[test]
    fn a_file_counts_with_one_good_bookmark() {
        let good = json!({"updatedAt": 1, "bookmarks": [{"uuid": "a1", "addedAt": 2}]});
        assert!(has_bookmarks(&good.to_string()));
        let with_project = json!({"updatedAt": 1, "projects": "/p",
            "bookmarks": [{"uuid": "", "addedAt": 2}, {"uuid": "b", "addedAt": 3, "writtenAt": 4}]});
        assert!(has_bookmarks(&with_project.to_string()));
        for bad in [
            json!({"updatedAt": 1, "bookmarks": []}),
            json!({"bookmarks": [{"uuid": "a1", "addedAt": 2}]}),
            json!({"updatedAt": 1, "bookmarks": [{"uuid": "a1"}]}),
            json!({"updatedAt": 1, "bookmarks": [{"uuid": "x".repeat(129), "addedAt": 2}]}),
            json!({"updatedAt": "1", "bookmarks": [{"uuid": "a1", "addedAt": 2}]}),
        ] {
            assert!(!has_bookmarks(&bad.to_string()), "{bad}");
        }
        assert!(!has_bookmarks("{"));
        assert!(!has_bookmarks(""));
    }

    #[test]
    fn the_reader_lists_the_sessions_with_bookmarks() {
        let root = tempfile::tempdir().unwrap();
        let cursor = root.path().join("cursor");
        let code = root.path().join("code");
        std::fs::create_dir_all(&cursor).unwrap();
        std::fs::create_dir_all(&code).unwrap();
        let marked = json!({"updatedAt": 1, "bookmarks": [{"uuid": "a1", "addedAt": 2}]});
        std::fs::write(cursor.join("s1.json"), marked.to_string()).unwrap();
        std::fs::write(code.join("s2.json"), marked.to_string()).unwrap();
        std::fs::write(
            cursor.join("s3.json"),
            json!({"updatedAt": 1, "bookmarks": []}).to_string(),
        )
        .unwrap();
        std::fs::write(cursor.join("empty.json"), "").unwrap();
        std::fs::write(cursor.join("notes.txt"), marked.to_string()).unwrap();
        std::fs::write(cursor.join("bad id.json"), marked.to_string()).unwrap();

        let dirs = vec![cursor.clone(), code.clone(), root.path().join("absent")];
        let mut reader = BookmarkReader::default();
        let found = reader.read(&dirs);
        assert_eq!(found, BTreeSet::from(["s1".to_string(), "s2".to_string()]));

        // The last bookmark taken off: the extension removes the file.
        std::fs::remove_file(code.join("s2.json")).unwrap();
        assert_eq!(reader.read(&dirs), BTreeSet::from(["s1".to_string()]));
        // A file that changed is read again.
        std::fs::write(
            cursor.join("s1.json"),
            json!({"updatedAt": 5, "bookmarks": []}).to_string() + "   ",
        )
        .unwrap();
        assert!(reader.read(&dirs).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_no_bookmarks_file() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("b");
        std::fs::create_dir_all(&dir).unwrap();
        let target = root.path().join("elsewhere.json");
        std::fs::write(
            &target,
            json!({"updatedAt": 1, "bookmarks": [{"uuid": "a1", "addedAt": 2}]}).to_string(),
        )
        .unwrap();
        std::os::unix::fs::symlink(&target, dir.join("s1.json")).unwrap();
        assert!(BookmarkReader::default().read(&[dir]).is_empty());
    }
}
