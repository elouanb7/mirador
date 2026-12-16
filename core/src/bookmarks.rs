//! « Signets » : the conversations and the answers of Claude's the user wants to find again.
//!
//! Those set in Mirador live in its base (`message_bookmarks`), with the start of the answer:
//! they read without the transcript. A whole conversation's has no line of the transcript
//! ([`WHOLE_CONVERSATION`]). Claude Code's (« Bookmark response » in the editor) show
//! beside them, read only: each is taken off where it was set.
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
use std::collections::{BTreeMap, HashMap};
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

/// The `uuid` of a bookmark set on a whole conversation.
pub const WHOLE_CONVERSATION: &str = "";

/// A bookmarked answer, or conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    /// The transcript's line holding the answer; [`WHOLE_CONVERSATION`] for a conversation.
    pub uuid: String,
    /// Milliseconds.
    pub added_at: i64,
    /// When the answer was written, when known.
    pub written_at: Option<i64>,
}

impl Bookmark {
    /// A whole conversation's, set at `added_at` (ms).
    pub fn of_conversation(added_at: i64) -> Bookmark {
        Bookmark {
            uuid: WHOLE_CONVERSATION.to_string(),
            added_at,
            written_at: None,
        }
    }

    pub fn is_of_conversation(&self) -> bool {
        self.uuid == WHOLE_CONVERSATION
    }
}

/// A bookmark as the lists show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownBookmark {
    pub session_id: String,
    /// The conversation's name.
    pub title: String,
    pub bookmark: Bookmark,
    /// The start of the answer, one line; empty when its transcript no longer holds it, and for
    /// a whole conversation.
    pub excerpt: String,
    /// Set in Claude Code: it is taken off there.
    pub from_claude_code: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum BookmarkError {
    #[error("{}", tr!("Session introuvable."))]
    UnknownSession,
    #[error("{}", tr!("Ce message ne peut pas porter de signet."))]
    NoAnswer,
    #[error("{}", tr!("Ce signet a été posé dans Claude Code : il se retire là-bas."))]
    ClaudeCodes,
}

/// The start of an answer, as a bookmark keeps it.
const EXCERPT_CHARS: usize = 160;

/// The start of `answer`, on one line, without its Markdown marks.
pub fn excerpt(answer: &str) -> String {
    let line = crate::transcript::scan::preview_line(answer).unwrap_or_default();
    crate::util::truncate(&line, EXCERPT_CHARS)
}

/// The transcript's line a thread's message (`<uuid>:<rank>`) comes from; `None` when the line
/// has no id of its own (`@<offset>`).
pub fn uuid_of(message_id: &str) -> Option<&str> {
    let (uuid, _) = message_id.rsplit_once(':')?;
    (!uuid.is_empty() && !uuid.starts_with('@')).then_some(uuid)
}

/// The bookmarks of a session's file, as the extension reads it.
pub fn parse(text: &str) -> Vec<Bookmark> {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    if !value.get("updatedAt").is_some_and(Value::is_number) {
        return Vec::new();
    }
    let ms = |entry: &Value, key: &str| entry.get(key).and_then(Value::as_f64).map(|n| n as i64);
    value
        .get("bookmarks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let uuid = entry.get("uuid").and_then(Value::as_str)?;
            (!uuid.is_empty() && uuid.chars().count() <= MAX_UUID_CHARS).then_some(())?;
            Some(Bookmark {
                uuid: uuid.to_string(),
                added_at: ms(entry, "addedAt")?,
                written_at: ms(entry, "writtenAt"),
            })
        })
        .collect()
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
    /// Each file as last read: its date, its size, its bookmarks.
    files: HashMap<PathBuf, (Option<SystemTime>, u64, Vec<Bookmark>)>,
}

/// Claude Code's bookmarks, by session.
pub type Bookmarks = BTreeMap<String, Vec<Bookmark>>;

impl BookmarkReader {
    /// The bookmarks in `dirs`; a session without any is left out.
    pub fn read(&mut self, dirs: &[PathBuf]) -> Bookmarks {
        let mut marked = Bookmarks::new();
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
                    .map(|(_, _, found)| found.clone());
                let found = known.unwrap_or_else(|| {
                    std::fs::read_to_string(&path).map_or_else(|_| Vec::new(), |text| parse(&text))
                });
                self.files
                    .insert(path.clone(), (stamp.0, stamp.1, found.clone()));
                seen.push(path);
                if !found.is_empty() {
                    // The same session in two editors: both lists, each answer once.
                    let list: &mut Vec<Bookmark> = marked.entry(session_id).or_default();
                    for bookmark in found {
                        if !list.iter().any(|b| b.uuid == bookmark.uuid) {
                            list.push(bookmark);
                        }
                    }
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

    fn sessions(found: &Bookmarks) -> Vec<&str> {
        found.keys().map(String::as_str).collect()
    }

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
        assert_eq!(
            parse(&good.to_string()),
            [Bookmark {
                uuid: "a1".into(),
                added_at: 2,
                written_at: None
            }]
        );
        let with_project = json!({"updatedAt": 1, "projects": "/p",
            "bookmarks": [{"uuid": "", "addedAt": 2}, {"uuid": "b", "addedAt": 3, "writtenAt": 4}]});
        assert_eq!(
            parse(&with_project.to_string()),
            [Bookmark {
                uuid: "b".into(),
                added_at: 3,
                written_at: Some(4)
            }]
        );
        for bad in [
            json!({"updatedAt": 1, "bookmarks": []}),
            json!({"bookmarks": [{"uuid": "a1", "addedAt": 2}]}),
            json!({"updatedAt": 1, "bookmarks": [{"uuid": "a1"}]}),
            json!({"updatedAt": 1, "bookmarks": [{"uuid": "x".repeat(129), "addedAt": 2}]}),
            json!({"updatedAt": "1", "bookmarks": [{"uuid": "a1", "addedAt": 2}]}),
        ] {
            assert!(parse(&bad.to_string()).is_empty(), "{bad}");
        }
        assert!(parse("{").is_empty());
        assert!(parse("").is_empty());
    }

    #[test]
    fn the_line_a_message_comes_from() {
        assert_eq!(uuid_of("0a1b-2c:1"), Some("0a1b-2c"));
        assert_eq!(uuid_of("@1204:0"), None);
        assert_eq!(uuid_of("0a1b"), None);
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
        assert_eq!(sessions(&found), ["s1", "s2"]);

        // The last bookmark taken off: the extension removes the file.
        std::fs::remove_file(code.join("s2.json")).unwrap();
        assert_eq!(sessions(&reader.read(&dirs)), ["s1"]);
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
