//! A session's name as Claude Code keeps it, and « Renommer ».
//!
//! Claude Code writes a session's names as lines of their own in its transcript:
//! - `{"type":"custom-title","sessionId":"…","customTitle":"…"}`: the name the user gave it
//!   (`/rename`, or « Rename » in the editor's list of sessions);
//! - `{"type":"ai-title","aiTitle":"…","sessionId":"…"}`: the title Claude Code wrote itself.
//!
//! The running `claude` writes them again now and then, so the latest one stays near the end of
//! the file. Its list of sessions shows the last `custom-title` of the file's end, else
//! `<folder>/<session id>/custom-title.json` (`{"customTitle": "…", "by": …, "at": …}`), else a
//! `custom-title` of the file's start, else the last `ai-title`. Mirador reads the same (the start
//! and the end of the file, then only what was appended), keeps what it found in its base, and
//! shows the first prompt when Claude Code has no name for the session.
//!
//! Renaming from Mirador appends the very line the editor's extension appends for a session it
//! does not run (`renameSession`): one line, written with a single `write` on a file opened in
//! append mode, never created, never rewritten. The extension then copies that line into the
//! session's other transcript files that hold no message yet; so does Mirador. A `claude`
//! running the session is not told (the extension tells it through its own channel), so it may
//! write its former name again later.

use crate::model::Snapshot;
use crate::store::{Store, StoreError};
use crate::transcript::{lines_backward, lines_forward};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Claude Code keeps at most this many characters of a name (`renameSession`).
pub const MAX_NAME_CHARS: usize = 200;
/// How much of a transcript's end is read for its names. Claude Code reads 64 KB; Mirador reads
/// a little more, for the lines of tool results that can fill that much on their own.
const TAIL_WINDOW: u64 = 256 * 1024;
/// How much of a transcript's start is read for its names, as Claude Code.
const HEAD_WINDOW: u64 = 64 * 1024;
/// A line longer than this is a message, not a name.
const NAME_LINE_MAX: usize = 16 * 1024;
/// `custom-title.json` is a few hundred bytes.
const SIDECAR_MAX: u64 = 64 * 1024;
/// A transcript file without messages (where the name is copied) is small.
const STUB_MAX: u64 = 1024 * 1024;
/// What makes a transcript line a message, as the extension checks before copying a name.
const MESSAGE_MARKS: [&[u8]; 3] = [
    b"\"type\":\"user\"",
    b"\"type\":\"assistant\"",
    b"\"subtype\":\"voice_call_talk\"",
];

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum NameError {
    #[error("{}", tr!("Le nom ne peut pas être vide."))]
    Empty,
    #[error("{}", tr!("Session introuvable."))]
    UnknownSession,
    #[error(
        "{}",
        tr!("Claude Code n’a pas encore enregistré cette conversation : elle se renomme une fois le premier message envoyé.")
    )]
    NoTranscript,
    #[error(
        "{}",
        tr!("Impossible d’écrire le nouveau nom dans la conversation : {0}", .0)
    )]
    Write(String),
}

/// The names Claude Code wrote for a session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    /// The name the user gave (`custom-title`, or `custom-title.json`).
    pub custom_title: Option<String>,
    /// The title Claude Code wrote itself (`ai-title`).
    pub ai_title: Option<String>,
}

impl Names {
    /// What Claude Code shows: the user's name, else its own title.
    pub fn shown(&self) -> Option<&str> {
        self.custom_title.as_deref().or(self.ai_title.as_deref())
    }

    /// `self` where it says something, `older` elsewhere.
    fn or(self, older: &Names) -> Names {
        Names {
            custom_title: self.custom_title.or_else(|| older.custom_title.clone()),
            ai_title: self.ai_title.or_else(|| older.ai_title.clone()),
        }
    }

    fn is_empty(&self) -> bool {
        self.custom_title.is_none() && self.ai_title.is_none()
    }
}

/// A name the user typed, as it is written: control characters as spaces, without the spaces
/// around, at most 200 characters. Empty is refused.
pub fn clean_name(text: &str) -> Result<String, NameError> {
    shown_name(text)
        .map(|name| {
            let cut: String = name.chars().take(MAX_NAME_CHARS).collect();
            cut.trim_end().to_string()
        })
        .ok_or(NameError::Empty)
}

/// A name read from a transcript, on one line; `None` when nothing is left.
fn shown_name(text: &str) -> Option<String> {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// A name line, as far as Mirador cares: its type and its name. A field of an unexpected type
/// reads as absent.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct NameLine {
    #[serde(rename = "type")]
    kind: Value,
    #[serde(rename = "customTitle")]
    custom_title: Value,
    #[serde(rename = "aiTitle")]
    ai_title: Value,
}

/// What one transcript line names, if it is a name line.
fn name_of_line(bytes: &[u8]) -> Option<(bool, String)> {
    if bytes.len() > NAME_LINE_MAX {
        return None;
    }
    let custom = contains(bytes, b"\"custom-title\"");
    if !custom && !contains(bytes, b"\"ai-title\"") {
        return None;
    }
    let line: NameLine = serde_json::from_slice(trim(bytes)).ok()?;
    match line.kind.as_str()? {
        "custom-title" => Some((true, shown_name(line.custom_title.as_str()?)?)),
        "ai-title" => Some((false, shown_name(line.ai_title.as_str()?)?)),
        _ => None,
    }
}

/// The last names among lines read from the end backward: the first ones found.
fn take_backward(names: &mut Names, bytes: &[u8]) {
    match name_of_line(bytes) {
        Some((true, name)) if names.custom_title.is_none() => names.custom_title = Some(name),
        Some((false, name)) if names.ai_title.is_none() => names.ai_title = Some(name),
        _ => {}
    }
}

/// The last names written between `start` and `end` (at most `budget` bytes before `end`).
fn names_before(file: &mut File, start: u64, end: u64, budget: u64) -> Names {
    let mut names = Names::default();
    // From the newline before `start`, so that the first line after it counts too.
    let from = start.saturating_sub(1);
    lines_backward(file, end, budget.min(end - from), |_, bytes| {
        take_backward(&mut names, bytes);
        names.custom_title.is_none() || names.ai_title.is_none()
    });
    names
}

/// The last names of the file's first bytes.
fn names_at_start(path: &Path) -> Names {
    let mut names = Names::default();
    lines_forward(path, HEAD_WINDOW, |bytes| {
        match name_of_line(bytes) {
            Some((true, name)) => names.custom_title = Some(name),
            Some((false, name)) => names.ai_title = Some(name),
            None => {}
        }
        true
    });
    names
}

/// `<folder>/<session id>/custom-title.json`, where Claude Code may keep the user's name apart.
pub fn sidecar_path(transcript: &Path, session_id: &str) -> Option<PathBuf> {
    Some(
        transcript
            .parent()?
            .join(session_id)
            .join("custom-title.json"),
    )
}

fn read_sidecar(transcript: &Path, session_id: &str) -> Option<String> {
    let path = sidecar_path(transcript, session_id)?;
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > SIDECAR_MAX {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    shown_name(value.get("customTitle")?.as_str()?)
}

/// The names of a transcript of `size` bytes. `previous`: what was found when the file was
/// `previous.0` bytes long; when it only grew since, only what was appended is read, and a name
/// found there is the newest.
pub fn read(path: &Path, session_id: &str, size: u64, previous: Option<(u64, &Names)>) -> Names {
    let Ok(mut file) = File::open(path) else {
        return previous.map(|(_, names)| names.clone()).unwrap_or_default();
    };
    match previous.filter(|(known, _)| size >= *known) {
        Some((known, names)) => {
            let found = names_before(&mut file, known, size, TAIL_WINDOW).or(names);
            if found.custom_title.is_some() {
                return found;
            }
            Names {
                custom_title: read_sidecar(path, session_id),
                ..found
            }
        }
        None => {
            let end = names_before(&mut file, 0, size, TAIL_WINDOW);
            let custom_title = end.custom_title.or_else(|| read_sidecar(path, session_id));
            let end = Names {
                custom_title,
                ..end
            };
            if end.custom_title.is_some() && end.ai_title.is_some() {
                return end;
            }
            end.or(&names_at_start(path))
        }
    }
}

// The base

/// Keeps the names found in a session's transcript. A name not found this time is kept from
/// before (it may have gone out of the part of the file read). Returns whether they changed.
pub fn save(store: &Store, session_id: &str, found: &Names) -> Result<bool, StoreError> {
    if found.is_empty() {
        return Ok(false);
    }
    let known = store.session_names_of(session_id)?.unwrap_or_default();
    let names = found.clone().or(&known);
    if names == known {
        return Ok(false);
    }
    store.set_session_names(session_id, &names)
}

/// Keeps the names exactly as found, none included: for a tool that keeps them all in one place
/// (Codex), where a name not found was taken off. Returns whether they changed.
pub fn replace(store: &Store, session_id: &str, found: &Names) -> Result<bool, StoreError> {
    let known = store.session_names_of(session_id)?.unwrap_or_default();
    if *found == known {
        return Ok(false);
    }
    store.set_session_names(session_id, found)
}

/// The snapshot's sessions under the name Claude Code shows for them; without one, their first
/// prompt (`Session::title`).
pub fn apply(store: &Store, snapshot: &mut Snapshot) -> Result<(), StoreError> {
    let names: HashMap<String, Names> = store.session_names()?;
    for session in &mut snapshot.sessions {
        match names.get(&session.session_id).and_then(Names::shown) {
            Some(name) => session.title = Some(name.to_string()),
            // A title kept raw from a block Claude Code adds (an older Mirador's).
            None if session.title.as_deref().is_some_and(|t| t.starts_with('<')) => {
                session.title = session
                    .title
                    .as_deref()
                    .and_then(crate::transcript::typed_prompt)
                    .map(|t| crate::util::first_line(&t, crate::engine::MAX_TITLE_CHARS));
            }
            None => {}
        }
    }
    Ok(())
}

// « Renommer »

/// The `custom-title` line Claude Code's extension writes, its fields in its order.
#[derive(Serialize)]
struct CustomTitleLine<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(rename = "sessionId")]
    session_id: &'a str,
    #[serde(rename = "customTitle")]
    custom_title: &'a str,
}

/// The line « Renommer » appends, newline included.
pub fn custom_title_line(session_id: &str, name: &str) -> String {
    let line = CustomTitleLine {
        kind: "custom-title",
        session_id,
        custom_title: name,
    };
    // Strings only: serializing cannot fail.
    let mut text = serde_json::to_string(&line).unwrap_or_default();
    text.push('\n');
    text
}

/// A file named after a session (`<session id>.jsonl`), nothing else.
fn is_transcript_of(path: &Path, session_id: &str) -> bool {
    crate::transcript::scan::session_id_of(path).as_deref() == Some(session_id)
}

/// Appends `line` to an existing, non-empty transcript: opened for appending only (never
/// created, never through a link), one `write` of the whole line.
fn append_line(path: &Path, line: &str) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A link in place of the transcript is refused.
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(std::io::Error::other(tr!(
            "ce n’est pas une conversation enregistrée"
        )));
    }
    let bytes = line.as_bytes();
    let written = file.write(bytes)?;
    if written != bytes.len() {
        // Never seen for a regular file: the rest goes on, as Claude Code does.
        file.write_all(&bytes[written..])?;
    }
    Ok(())
}

/// A transcript file of the session with no message in it yet (Claude Code makes them in the
/// session's other project folders).
fn is_stub(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > STUB_MAX {
        return false;
    }
    let mut text = Vec::new();
    if File::open(path)
        .and_then(|mut f| f.read_to_end(&mut text))
        .is_err()
    {
        return false;
    }
    !MESSAGE_MARKS.iter().any(|mark| contains(&text, mark))
}

/// « Renommer » : appends the `custom-title` line to the session's transcript (`transcript`,
/// a file named `<session id>.jsonl`), then copies it into the session's files without
/// messages in the other folders of `projects`. Returns the name as written.
pub fn rename(
    projects: &Path,
    transcript: &Path,
    session_id: &str,
    name: &str,
) -> Result<String, NameError> {
    let name = clean_name(name)?;
    if !is_transcript_of(transcript, session_id) {
        return Err(NameError::NoTranscript);
    }
    let line = custom_title_line(session_id, &name);
    append_line(transcript, &line).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => NameError::NoTranscript,
        _ => NameError::Write(error.to_string()),
    })?;
    let file_name = format!("{session_id}.jsonl");
    let folders = std::fs::read_dir(projects).into_iter().flatten().flatten();
    for folder in folders {
        let other = folder.path().join(&file_name);
        if other == transcript || !is_stub(&other) {
            continue;
        }
        if let Err(error) = append_line(&other, &line) {
            eprintln!("mirador: cannot copy the new name into a session file: {error}");
        }
    }
    Ok(name)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn trim(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |i| i + 1);
    &bytes[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Session, SessionState};
    use serde_json::json;

    fn write_lines(path: &Path, lines: &[String]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = File::create(path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    fn append(path: &Path, lines: &[String]) {
        let mut file = OpenOptions::new().append(true).open(path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    fn prompt(text: &str) -> String {
        json!({"type": "user", "message": {"role": "user", "content": text}, "sessionId": "s1"})
            .to_string()
    }

    fn ai(title: &str) -> String {
        json!({"type": "ai-title", "aiTitle": title, "sessionId": "s1"}).to_string()
    }

    /// As the running `claude` writes it (its fields in another order).
    fn custom(title: &str) -> String {
        format!(
            "{{\"type\":\"custom-title\",\"customTitle\":{},\"sessionId\":\"s1\"}}",
            serde_json::to_string(title).unwrap()
        )
    }

    fn size(path: &Path) -> u64 {
        std::fs::metadata(path).unwrap().len()
    }

    #[test]
    fn the_users_name_wins_over_claudes_title() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p/s1.jsonl");
        write_lines(
            &path,
            &[
                prompt("Corrige le login"),
                ai("Fix login redirect"),
                custom("Login"),
                ai("Fix login redirect loop"),
            ],
        );
        let names = read(&path, "s1", size(&path), None);
        assert_eq!(names.custom_title.as_deref(), Some("Login"));
        assert_eq!(names.ai_title.as_deref(), Some("Fix login redirect loop"));
        assert_eq!(names.shown(), Some("Login"));
    }

    #[test]
    fn the_last_title_of_each_kind_counts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p/s1.jsonl");
        write_lines(
            &path,
            &[
                ai("Premier"),
                custom("Avant"),
                ai("Second"),
                custom("Après"),
            ],
        );
        let names = read(&path, "s1", size(&path), None);
        assert_eq!(names.custom_title.as_deref(), Some("Après"));
        assert_eq!(names.ai_title.as_deref(), Some("Second"));
    }

    #[test]
    fn a_grown_file_is_read_from_where_it_was_left() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p/s1.jsonl");
        write_lines(&path, &[prompt("Corrige le login"), ai("Fix login")]);
        let first = read(&path, "s1", size(&path), None);
        assert_eq!(first.shown(), Some("Fix login"));
        let known = size(&path);
        // The first line appended counts, right after the old end.
        append(&path, &[custom("Connexion"), prompt("Et le logout")]);
        let names = read(&path, "s1", size(&path), Some((known, &first)));
        assert_eq!(names.custom_title.as_deref(), Some("Connexion"));
        assert_eq!(names.ai_title.as_deref(), Some("Fix login"));
        // Nothing new: what was known stays.
        let known = size(&path);
        append(&path, &[prompt("Encore")]);
        let again = read(&path, "s1", size(&path), Some((known, &names)));
        assert_eq!(again, names);
    }

    #[test]
    fn the_sidecar_names_the_session_when_the_end_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p/s1.jsonl");
        // The start's name, out of the end read.
        let filler: Vec<String> = (0..400).map(|_| prompt(&"x".repeat(1000))).collect();
        let lines: Vec<String> = [vec![custom("Ancien")], filler, vec![ai("Titre")]].concat();
        write_lines(&path, &lines);
        assert_eq!(
            read(&path, "s1", size(&path), None).custom_title.as_deref(),
            Some("Ancien")
        );
        std::fs::create_dir_all(dir.path().join("p/s1")).unwrap();
        std::fs::write(
            dir.path().join("p/s1/custom-title.json"),
            json!({"customTitle": "  Nom gardé à part ", "by": "host", "at": "2026-12-01T10:00:00Z"})
                .to_string(),
        )
        .unwrap();
        let names = read(&path, "s1", size(&path), None);
        // The sidecar comes before the start, as in Claude Code's list.
        assert_eq!(names.custom_title.as_deref(), Some("Nom gardé à part"));
        assert_eq!(names.ai_title.as_deref(), Some("Titre"));
    }

    #[test]
    fn odd_lines_and_messages_are_no_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p/s1.jsonl");
        write_lines(
            &path,
            &[
                prompt("Écris une ligne \"custom-title\" pour tester"),
                json!({"type": "custom-title", "customTitle": 42}).to_string(),
                json!({"type": "ai-title", "aiTitle": "   "}).to_string(),
                "{\"type\":\"custom-title\",\"customTi".to_string(),
            ],
        );
        assert_eq!(read(&path, "s1", size(&path), None), Names::default());
        assert_eq!(
            read(&dir.path().join("absent.jsonl"), "s1", 10, None),
            Names::default()
        );
    }

    #[test]
    fn names_are_cleaned_and_capped() {
        assert_eq!(
            clean_name("  Refonte\tdu\nlogin  ").unwrap(),
            "Refonte du login"
        );
        assert_eq!(clean_name(" \n\t "), Err(NameError::Empty));
        let long = "é".repeat(MAX_NAME_CHARS + 20);
        assert_eq!(clean_name(&long).unwrap().chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn the_line_is_the_extensions_byte_for_byte() {
        assert_eq!(
            custom_title_line("0b1c-2d", "Refonte « login » / \"v2\""),
            "{\"type\":\"custom-title\",\"sessionId\":\"0b1c-2d\",\"customTitle\":\"Refonte « login » / \\\"v2\\\"\"}\n"
        );
    }

    #[test]
    fn renaming_appends_one_line_and_keeps_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let path = projects.join("-w-app/s1.jsonl");
        write_lines(&path, &[prompt("Corrige le login"), ai("Fix login")]);
        let before = std::fs::read(&path).unwrap();
        let name = rename(&projects, &path, "s1", "  Connexion  ").unwrap();
        assert_eq!(name, "Connexion");
        let after = std::fs::read(&path).unwrap();
        assert!(after.starts_with(&before));
        assert_eq!(
            &after[before.len()..],
            custom_title_line("s1", "Connexion").as_bytes()
        );
        assert_eq!(
            read(&path, "s1", size(&path), None).shown(),
            Some("Connexion")
        );
    }

    #[test]
    fn renaming_copies_the_line_into_the_sessions_empty_files_only() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let main = projects.join("-w-app/s1.jsonl");
        write_lines(&main, &[prompt("Corrige le login")]);
        let stub = projects.join("-w-app-worktree/s1.jsonl");
        write_lines(
            &stub,
            &[json!({"type": "permission-mode", "sessionId": "s1"}).to_string()],
        );
        let full = projects.join("-w-other/s1.jsonl");
        write_lines(&full, &[prompt("Autre")]);
        let empty = projects.join("-w-empty/s1.jsonl");
        std::fs::create_dir_all(empty.parent().unwrap()).unwrap();
        File::create(&empty).unwrap();
        let other_session = projects.join("-w-app-worktree/s2.jsonl");
        write_lines(&other_session, &[ai("x")]);
        // A voice exchange counts as a message, as in the extension.
        let voice = projects.join("-w-voice/s1.jsonl");
        write_lines(
            &voice,
            &[
                json!({"type": "system", "subtype": "voice_call_talk", "sessionId": "s1"})
                    .to_string(),
            ],
        );
        let untouched = |path: &Path| std::fs::read(path).unwrap();
        let (full_before, other_before) = (untouched(&full), untouched(&other_session));
        let voice_before = untouched(&voice);

        rename(&projects, &main, "s1", "Connexion").unwrap();

        let line = custom_title_line("s1", "Connexion");
        assert!(std::fs::read_to_string(&stub).unwrap().ends_with(&line));
        assert_eq!(untouched(&full), full_before);
        assert_eq!(untouched(&voice), voice_before);
        assert_eq!(size(&empty), 0);
        assert_eq!(untouched(&other_session), other_before);
    }

    #[test]
    fn renaming_refuses_what_is_not_the_sessions_transcript() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let path = projects.join("-w-app/s1.jsonl");
        assert_eq!(
            rename(&projects, &path, "s1", "Nom"),
            Err(NameError::NoTranscript)
        );
        // Never created.
        assert!(!path.exists());
        write_lines(&path, &[prompt("x")]);
        assert_eq!(rename(&projects, &path, "s1", "  "), Err(NameError::Empty));
        // Another session's file, or an empty one.
        assert_eq!(
            rename(&projects, &path, "s2", "Nom"),
            Err(NameError::NoTranscript)
        );
        let empty = projects.join("-w-app/s3.jsonl");
        File::create(&empty).unwrap();
        assert!(matches!(
            rename(&projects, &empty, "s3", "Nom"),
            Err(NameError::Write(_))
        ));
        assert_eq!(size(&empty), 0);
    }

    #[cfg(unix)]
    #[test]
    fn renaming_never_follows_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let target = dir.path().join("elsewhere.jsonl");
        write_lines(&target, &[prompt("x")]);
        let before = std::fs::read(&target).unwrap();
        let link = projects.join("-w-app/s1.jsonl");
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(rename(&projects, &link, "s1", "Nom").is_err());
        assert_eq!(std::fs::read(&target).unwrap(), before);
    }

    #[test]
    fn a_scanned_transcript_names_its_session() {
        use crate::transcript::{feed, scan::Scanner};
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let path = projects.join("-w-app/s1.jsonl");
        let line = |kind: &str, text: &str| {
            json!({"type": kind, "cwd": "/w/app", "sessionId": "s1",
                   "timestamp": "2026-12-01T10:00:00.000Z",
                   "message": {"role": kind, "content": text}})
            .to_string()
        };
        write_lines(
            &path,
            &[
                line("user", "<pasted_content id=\"412f\">\nRefais le menu"),
                line("assistant", "Fait."),
                ai("Refonte du menu"),
            ],
        );
        let store = Store::open_in_memory().unwrap();
        let mut scanner = Scanner::new(projects.clone(), &[]);
        let now = crate::util::now_ms();
        let shown = |store: &Store| {
            let mut snapshot = store.snapshot(0).unwrap();
            apply(store, &mut snapshot).unwrap();
            snapshot.session("s1").unwrap().title.clone()
        };
        scanner.scan(now);
        for update in scanner.take_updates(now) {
            feed::apply(&store, &[], &update).unwrap();
        }
        // The first prompt, cleaned, stays underneath.
        assert_eq!(
            store.session("s1").unwrap().unwrap().title.as_deref(),
            Some("Refais le menu")
        );
        assert_eq!(shown(&store).as_deref(), Some("Refonte du menu"));

        rename(&projects, &path, "s1", "Menu").unwrap();
        scanner.scan(now + 1);
        let updates = scanner.take_updates(now + 1);
        assert_eq!(updates.len(), 1);
        assert!(feed::apply(&store, &[], &updates[0]).unwrap());
        assert_eq!(shown(&store).as_deref(), Some("Menu"));
    }

    fn session(id: &str, title: Option<&str>) -> Session {
        Session {
            session_id: id.into(),
            workspace_id: None,
            title: title.map(str::to_string),
            state: SessionState::Idle,
            cwd: PathBuf::from("/w/app"),
            transcript_path: None,
            entrypoint: None,
            started_at: 1,
            last_activity_at: 1,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    #[test]
    fn the_base_keeps_names_and_the_snapshot_shows_them() {
        let store = Store::open_in_memory().unwrap();
        store
            .save_session(&session("s1", Some("Corrige le login")))
            .unwrap();
        store.save_session(&session("s2", Some("Autre"))).unwrap();
        let ai_only = Names {
            custom_title: None,
            ai_title: Some("Fix login".into()),
        };
        assert!(save(&store, "s1", &ai_only).unwrap());
        assert!(!save(&store, "s1", &ai_only).unwrap());
        // Nothing found this time: what was known stays.
        assert!(!save(&store, "s1", &Names::default()).unwrap());
        let renamed = Names {
            custom_title: Some("Connexion".into()),
            ai_title: None,
        };
        assert!(save(&store, "s1", &renamed).unwrap());
        assert_eq!(
            store.session_names_of("s1").unwrap(),
            Some(Names {
                custom_title: Some("Connexion".into()),
                ai_title: Some("Fix login".into()),
            })
        );
        // A session the base does not hold gets no row.
        assert!(!save(&store, "absent", &renamed).unwrap());

        let mut snapshot = store.snapshot(0).unwrap();
        apply(&store, &mut snapshot).unwrap();
        let title = |id: &str| snapshot.session(id).unwrap().title.clone();
        assert_eq!(title("s1").as_deref(), Some("Connexion"));
        assert_eq!(title("s2").as_deref(), Some("Autre"));
        // The first prompt stays in the base.
        assert_eq!(
            store.session("s1").unwrap().unwrap().title.as_deref(),
            Some("Corrige le login")
        );
    }
}
