//! « Rechercher une conversation » : the sessions whose title, project or messages hold some
//! words, over what the user and Claude wrote in every conversation Mirador knows (the tools'
//! calls and outputs aside). Case and accents do not count, as in the search inside a
//! conversation (`chat_tools::search`), which takes over once one is opened.
//!
//! The messages are read once from the transcripts (about 1 s for 2.5 GB the first time), kept
//! in memory, then only what Claude Code appended is read.

use crate::conversation::{ChatRole, Conversation, messages_of};
use crate::transcript::Line;
use crate::util::fold;
use memchr::memmem;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// An excerpt: this much before the words found, and in all.
const EXCERPT_BEFORE: usize = 32;
const EXCERPT_CHARS: usize = 140;
/// Read at a time from a transcript.
const CHUNK_BYTES: usize = 4 * 1024 * 1024;
/// Transcripts read at once.
const READERS: usize = 6;

/// A message as the search keeps it.
#[derive(Debug, Clone)]
pub struct MessageText {
    /// The thread's message (`<uuid>:<rank>`).
    pub message_id: String,
    pub role: ChatRole,
    /// Milliseconds; 0 when the line does not tell.
    pub at: i64,
    pub text: String,
    folded: String,
}

/// A transcript read up to `end`, just after a complete line.
#[derive(Debug, Default)]
struct IndexedFile {
    end: u64,
    texts: Vec<MessageText>,
}

impl IndexedFile {
    fn update(&mut self, path: &Path) -> io::Result<()> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        if size < self.end {
            // Written anew: read again.
            *self = Self::default();
        }
        if size == self.end {
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.end))?;
        let mut file = file.take(size - self.end);
        let mut bytes: Vec<u8> = Vec::with_capacity(CHUNK_BYTES);
        // By chunks, a line longer than one (an image) growing the buffer: a transcript may
        // weigh hundreds of megabytes.
        while file
            .by_ref()
            .take(CHUNK_BYTES as u64)
            .read_to_end(&mut bytes)?
            > 0
        {
            let mut start = 0;
            // Only complete lines: the last one may still be being written.
            for newline in memchr::memchr_iter(b'\n', &bytes) {
                self.read_line(&bytes[start..newline], self.end + start as u64);
                start = newline + 1;
            }
            self.end += start as u64;
            bytes.drain(..start);
        }
        Ok(())
    }

    fn read_line(&mut self, line: &[u8], offset: u64) {
        if !may_hold_words(line) {
            return;
        }
        let Some(parsed) = Line::parse(line) else {
            return;
        };
        self.texts.extend(
            messages_of(&parsed, offset, None)
                .into_iter()
                .filter(|m| m.role != ChatRole::Tool)
                .map(|m| MessageText {
                    folded: fold(&m.text),
                    message_id: m.id,
                    role: m.role,
                    at: m.at,
                    text: m.text,
                }),
        );
    }
}

/// Most of a transcript is tools' outputs and images: only the lines that may hold a prompt or
/// an answer are decoded.
fn may_hold_words(line: &[u8]) -> bool {
    let has = |needle: &[u8]| memmem::find(line, needle).is_some();
    if has(br#""type":"assistant""#) {
        return has(br#""type":"text""#);
    }
    if has(br#""type":"attachment""#) {
        return has(br#""queued_command""#);
    }
    has(br#""type":"user""#) && !has(br#""tool_use_id""#)
}

/// What the words matched in a conversation.
#[derive(Debug, Clone, PartialEq)]
pub struct ConversationMatch {
    pub conversation: Conversation,
    /// The latest message holding the words, around them; `None` when the title or the project
    /// matched alone.
    pub excerpt: Option<String>,
    /// The messages holding the words.
    pub messages: u32,
}

/// The messages of the transcripts, read when first searched.
#[derive(Default)]
pub struct ConversationIndex {
    files: Mutex<HashMap<PathBuf, Arc<Mutex<IndexedFile>>>>,
}

impl ConversationIndex {
    /// Reads what is new in `paths`, several files at once. One that cannot be read is left as
    /// it was.
    fn update(&self, paths: &[PathBuf]) {
        let files: Vec<(PathBuf, Arc<Mutex<IndexedFile>>)> = {
            let mut known = lock(&self.files);
            paths
                .iter()
                .map(|p| (p.clone(), Arc::clone(known.entry(p.clone()).or_default())))
                .collect()
        };
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..READERS.min(files.len()) {
                scope.spawn(|| {
                    while let Some((path, file)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let _ = lock(file).update(path);
                    }
                });
            }
        });
    }

    fn with<T>(&self, path: &Path, read: impl FnOnce(&IndexedFile) -> T) -> Option<T> {
        let file = Arc::clone(lock(&self.files).get(path)?);
        let file = lock(&file);
        Some(read(&file))
    }

    /// The message of `path` written by the transcript's line `uuid`, read if needed: its
    /// answer, for a bookmark.
    pub fn message(&self, path: &Path, uuid: &str) -> Option<MessageText> {
        self.update(&[path.to_path_buf()]);
        self.with(path, |file| {
            file.texts
                .iter()
                .find(|t| crate::bookmarks::uuid_of(&t.message_id) == Some(uuid))
                .cloned()
        })?
    }

    /// The conversations matching `query`, out of `conversations` (in the list's order) and
    /// their transcripts: those whose title or project matches first. Empty for an empty query.
    pub fn search(
        &self,
        conversations: Vec<Conversation>,
        transcripts: &HashMap<String, PathBuf>,
        query: &str,
    ) -> Vec<ConversationMatch> {
        let words = fold(query.trim());
        if words.is_empty() {
            return Vec::new();
        }
        let paths: Vec<PathBuf> = conversations
            .iter()
            .filter_map(|c| transcripts.get(&c.session_id).cloned())
            .collect();
        self.update(&paths);
        let mut by_name = Vec::new();
        let mut by_message = Vec::new();
        for conversation in conversations {
            let named = [
                &conversation.title,
                &conversation.workspace_name,
                &conversation.callsign,
                &conversation.folder,
            ]
            .iter()
            .any(|name| fold(name).contains(&words))
                || conversation.session_id == query.trim();
            let (messages, excerpt) = transcripts
                .get(&conversation.session_id)
                .and_then(|path| {
                    self.with(path, |file| {
                        let mut found = file.texts.iter().filter(|t| t.folded.contains(&words));
                        let last = found.next_back();
                        let count = found.count() as u32 + u32::from(last.is_some());
                        (count, last.map(|t| excerpt(&t.text, &words)))
                    })
                })
                .unwrap_or_default();
            let found = ConversationMatch {
                conversation,
                excerpt,
                messages,
            };
            if named {
                by_name.push(found);
            } else if messages > 0 {
                by_message.push(found);
            }
        }
        by_name.append(&mut by_message);
        by_name
    }
}

/// The text around the first `words` (folded), on one line.
fn excerpt(text: &str, words: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = line.chars().collect();
    // Where the words start, counted in characters of the text as written (folding changes
    // some lengths: « œ »).
    let start = fold(&line)
        .find(words)
        .map(|offset| {
            let mut length = 0;
            chars
                .iter()
                .take_while(|c| {
                    length += fold(c.encode_utf8(&mut [0; 4])).len();
                    length <= offset
                })
                .count()
        })
        .unwrap_or(0);
    let from = start.saturating_sub(EXCERPT_BEFORE);
    // From a word's start.
    let from = if from == 0 {
        0
    } else {
        (from..start).find(|i| chars[i - 1] == ' ').unwrap_or(from)
    };
    let to = chars.len().min(from + EXCERPT_CHARS);
    let mut out: String = chars[from..to].iter().collect();
    if from > 0 {
        out.insert(0, '…');
    }
    if to < chars.len() {
        out.push('…');
    }
    out
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SessionState;
    use crate::transcript::tests::{assistant, tool_result, user};
    use serde_json::json;
    use std::io::Write;

    const AT: &str = "2026-12-01T10:00:00.000Z";

    fn conversation(id: &str, title: &str) -> Conversation {
        Conversation {
            session_id: id.into(),
            workspace_id: None,
            workspace_name: "Portail client".into(),
            one_off: false,
            title: title.into(),
            state: SessionState::Idle,
            state_label: String::new(),
            last_message: None,
            last_activity_at: 0,
            last_prompt_at: 0,
            in_editor: true,
            folder: "~/Code/portail".into(),
            callsign: String::new(),
            pinned: false,
            bookmarked: false,
        }
    }

    fn write(path: &Path, lines: &[String]) {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    #[test]
    fn finds_conversations_by_title_and_by_message() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.jsonl"), dir.path().join("b.jsonl"));
        write(
            &a,
            &[
                user("Corrige les créneaux du planning", AT),
                assistant(
                    json!([{"type": "text", "text": "Les Créneaux sont corrigés."}]),
                    "end_turn",
                    "2026-12-01T10:00:01.000Z",
                ),
            ],
        );
        write(&b, &[user("Ajoute un export", AT)]);
        let transcripts = HashMap::from([("a".to_string(), a), ("b".to_string(), b.clone())]);
        let index = ConversationIndex::default();
        let search = |query: &str| {
            let list = vec![
                conversation("a", "Planning"),
                conversation("b", "Export des creneaux"),
            ];
            index
                .search(list, &transcripts, query)
                .into_iter()
                .map(|m| (m.conversation.session_id, m.messages, m.excerpt))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            search("CRENEAUX"),
            [
                ("b".to_string(), 0, None),
                (
                    "a".to_string(),
                    2,
                    Some("Les Créneaux sont corrigés.".to_string())
                ),
            ]
        );
        assert_eq!(search("portail").len(), 2);
        assert!(search("  ").is_empty());
        assert!(search("introuvable").is_empty());
        // What Claude Code appends is found at the next search; a tool's output never is.
        write(
            &b,
            &[tool_result(AT), user("Et les outputs introuvables ?", AT)],
        );
        assert_eq!(search("introuvable").len(), 1);
        assert_eq!(search("output")[0].1, 1);
    }

    #[test]
    fn an_excerpt_starts_a_little_before_the_words() {
        let text = format!(
            "{} le cœur du problème est ici {}",
            "mot ".repeat(30),
            "fin ".repeat(60)
        );
        let found = excerpt(&text, &fold("problème"));
        assert!(found.starts_with('…') && found.ends_with('…'));
        assert!(found.contains("le cœur du problème est ici"));
        assert!(found.chars().count() <= EXCERPT_CHARS + 2);
        assert_eq!(excerpt("Tout court", "tout"), "Tout court");
    }
}
