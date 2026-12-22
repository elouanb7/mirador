//! « Images et liens » : what Claude showed the user in a conversation, in the order sent: the
//! addresses in his answers (an artifact, a page to check) and the images he named, looked at
//! or made (a render, a capture of what a screen looks like). Not the files he read or changed,
//! the pages he fetched or searched, nor what the user joined: that was noise (asked by Elouan).
//!
//! Read from the transcript, from its start, then only what Claude Code appends (kept per
//! file, like the messages). Everything below is decoded, and [`shown`] keeps what is listed:
//!
//! - Claude's tools: `Read`, `Edit`, `MultiEdit`, `Write`, `NotebookEdit` (their path; a write
//!   becomes « Créé » or « Modifié » once its result says which), `WebFetch` (its address),
//!   `WebSearch` (its query).
//! - The addresses in the user's prompts and in Claude's answers; the paths of images in
//!   Claude's answers, when the file exists.
//! - What the user joined: the files mentioned with `@` (Claude Code adds them on lines of
//!   their own), the images pasted into a prompt, the file open in the editor.
//!
//! Each item names the chat message it belongs to (the same id as the thread's) and how far
//! from the end of the conversation it is: a click in the list scrolls the thread there, after
//! reading as many older messages as needed.

use super::changes::{self, Change, ConversationChanges};
use super::is_image_path;
use super::search::{self, IndexedText, SearchResults};
use crate::conversation::{input_diff, message_base, messages_of, short_path};
use crate::model::AgentKind;
use crate::present;
use crate::transcript::format::Format;
use crate::transcript::{Entry, Line, ToolCall};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// A transcript larger than this is read from this far before its end only.
const READ_BUDGET: u64 = 512 * 1024 * 1024;
/// Transcripts kept, most recently read last.
const CACHED_FILES: usize = 8;
/// Longest name shown for an address or a query.
const NAME_CHARS: usize = 160;
/// The folder Mirador copies the files it joins to a message into, in the project (see
/// [`super::compose`]).
pub const ATTACHMENTS_FOLDER: &str = ".mirador/attachments";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkKind {
    File,
    Image,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sender {
    /// « Moi ».
    User,
    Claude,
}

/// What happened to a file or a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkAction {
    /// Claude read it (`Read`).
    Read,
    /// Claude changed it (`Edit`, `MultiEdit`, `NotebookEdit`, a write over an existing file).
    Edited,
    /// Claude wrote it where there was nothing (`Write`, result `create`).
    Created,
    /// Claude wrote it, the result not read yet.
    Written,
    /// The user mentioned it with `@`.
    Mentioned,
    /// The user joined it: an image pasted into a prompt, a file Mirador copied into the
    /// project.
    Attached,
    /// The file open in the editor when the user wrote.
    Opened,
    /// Claude read the page (`WebFetch`).
    Fetched,
    /// Claude searched the web (`WebSearch`): the query, no address.
    Searched,
    /// An address in a prompt or an answer.
    Linked,
}

/// Which items to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkFilter {
    All,
    /// Images (the only files listed).
    Files,
    Links,
}

/// One item of the list. Events of the same kind that follow each other (a file read three
/// times in a row) make one item.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatLink {
    pub kind: LinkKind,
    pub sender: Sender,
    pub action: LinkAction,
    /// Short: a path relative to the session's folder, an address without `https://`.
    pub name: String,
    /// The full path, the full address, or the query.
    pub target: String,
    /// What « Ouvrir » opens: the address, or the file's path; `None` for a search, or an
    /// image pasted without a file.
    pub open: Option<String>,
    /// « Lu », « Modifié · +42 −9 », « Créé », « Image », « Lien ».
    pub label: String,
    /// « Moi » or « Claude ».
    pub sender_label: String,
    /// Milliseconds; 0 when the transcript does not tell.
    pub at: i64,
    /// « 17:52 ».
    pub time: String,
    /// The chat message it belongs to (the thread's id).
    pub message_id: String,
    /// How many messages from that one to the last, both counted: the thread must hold at
    /// least this many to show it.
    pub messages_from_end: u64,
    /// Events merged into this item.
    pub count: u32,
}

/// A conversation's links and files.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConversationLinks {
    /// In the order they were sent, merged, filtered.
    pub items: Vec<ChatLink>,
    /// Items without filter, images, links.
    pub total: u32,
    pub files: u32,
    pub links: u32,
    /// The chat messages of the conversation (as far as it was read).
    pub message_count: u64,
    /// `false` when the transcript was too long to be read from its start.
    pub complete: bool,
}

/// Reads the links and files of conversations, keeping what was decoded per transcript.
#[derive(Default)]
pub struct LinkReader {
    files: Vec<CachedFile>,
    /// The interface's language when `files` were decoded: the pasted images' names are in it.
    language: Option<crate::i18n::Language>,
}

struct CachedFile {
    path: PathBuf,
    format: Format,
    modified_at: i64,
    /// Where reading started (0 unless the file was too long), and just after the last
    /// complete line read.
    start: u64,
    end: u64,
    events: Vec<Event>,
    /// Chat messages decoded so far.
    messages: u64,
    /// The latest prompt's message, for what Claude Code attaches after it.
    last_prompt: Option<(String, u64)>,
    /// Tool calls waiting for their result, by call id: the event they made.
    pending: HashMap<String, usize>,
    /// The words of the messages, for « Rechercher dans la conversation ».
    texts: Vec<IndexedText>,
}

/// One thing that happened to a file or a link.
#[derive(Debug, Clone)]
struct Event {
    kind: LinkKind,
    sender: Sender,
    action: LinkAction,
    name: String,
    target: String,
    open: Option<String>,
    at: i64,
    message_id: String,
    /// The message's rank from where reading started.
    message_index: u64,
    added: u32,
    removed: u32,
    /// Its tool's result was an error: nothing happened to the file.
    failed: bool,
    /// Its tool's result came back, without an error.
    done: bool,
}

impl LinkReader {
    /// The links and files of the transcript, merged and filtered. `cwd`: the session's
    /// folder, to show paths relative to it.
    pub fn read(
        &mut self,
        path: &Path,
        cwd: Option<&Path>,
        filter: LinkFilter,
    ) -> io::Result<ConversationLinks> {
        Ok(self.decoded(path, cwd)?.links(filter))
    }

    /// The files Claude changed in the transcript (see [`super::changes`]).
    pub fn changes(&mut self, path: &Path, cwd: Option<&Path>) -> io::Result<ConversationChanges> {
        Ok(self.decoded(path, cwd)?.changes())
    }

    /// The messages of the transcript holding `query` (see [`super::search`]).
    pub fn search(
        &mut self,
        path: &Path,
        cwd: Option<&Path>,
        query: &str,
    ) -> io::Result<SearchResults> {
        let file = self.decoded(path, cwd)?;
        Ok(SearchResults {
            hits: search::find(&file.texts, query, file.messages),
            complete: file.start == 0,
        })
    }

    /// Where the thread shows the transcript's line `uuid` (a bookmarked answer); `None` when
    /// the conversation no longer holds it.
    pub fn place(
        &mut self,
        path: &Path,
        cwd: Option<&Path>,
        uuid: &str,
    ) -> io::Result<Option<search::SearchHit>> {
        let file = self.decoded(path, cwd)?;
        Ok(search::place(&file.texts, uuid, file.messages))
    }

    /// The transcript decoded up to its end: whole the first time, then only what Claude Code
    /// appended.
    fn decoded(&mut self, path: &Path, cwd: Option<&Path>) -> io::Result<&CachedFile> {
        // « Langue » changed since: what was decoded is read again in the new one.
        let language = crate::i18n::current();
        if self.language.replace(language) != Some(language) {
            self.files.clear();
        }
        let meta = std::fs::metadata(path)?;
        let size = meta.len();
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        let index = self.files.iter().position(|f| f.path == path);
        let mut file = File::open(path)?;
        let mut cached = index
            .map(|i| self.files.remove(i))
            // Rewritten rather than appended to: start over.
            .filter(|f| size > f.end || (size == f.end && modified_at == f.modified_at))
            .unwrap_or_else(|| {
                let start = start_offset(&mut file, size);
                CachedFile {
                    path: path.to_path_buf(),
                    format: Format::of(path),
                    modified_at,
                    start,
                    end: start,
                    events: Vec::new(),
                    messages: 0,
                    last_prompt: None,
                    pending: HashMap::new(),
                    texts: Vec::new(),
                }
            });
        cached.read_appended(&mut file, size, cwd)?;
        cached.modified_at = modified_at;
        let excess = (self.files.len() + 1).saturating_sub(CACHED_FILES);
        self.files.drain(..excess);
        self.files.push(cached);
        Ok(&self.files[self.files.len() - 1])
    }
}

/// Where reading starts: the file's start, or the first line of its last [`READ_BUDGET`]
/// bytes.
fn start_offset(file: &mut File, size: u64) -> u64 {
    if size <= READ_BUDGET {
        return 0;
    }
    let from = size - READ_BUDGET;
    if file.seek(SeekFrom::Start(from)).is_err() {
        return 0;
    }
    let mut skipped = Vec::new();
    match BufReader::new(file.take(READ_BUDGET)).read_until(b'\n', &mut skipped) {
        Ok(n) => from + n as u64,
        Err(_) => 0,
    }
}

impl CachedFile {
    /// Decodes the complete lines Claude Code appended since the last read.
    fn read_appended(&mut self, file: &mut File, size: u64, cwd: Option<&Path>) -> io::Result<()> {
        if size <= self.end {
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.end))?;
        let mut reader = BufReader::with_capacity(1 << 20, file.take(size - self.end));
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = reader.read_until(b'\n', &mut line)?;
            // The end, or a line still being written: left for the next read.
            if read == 0 || line.last() != Some(&b'\n') {
                break;
            }
            let offset = self.end;
            self.end += read as u64;
            for parsed in self.format.lines(&line, offset) {
                self.take_line(&parsed, offset, cwd);
            }
        }
        Ok(())
    }

    fn take_line(&mut self, line: &Line, offset: u64, cwd: Option<&Path>) {
        let at = line.at().unwrap_or(0);
        // Results first: they finish what earlier calls started.
        self.take_results(line);
        if line.kind.as_deref() == Some("attachment") && !line.sidechain {
            self.take_attachment(line, at, cwd);
        }
        let first = self.messages;
        let messages = messages_of(line, offset, cwd);
        let count = messages.len() as u64;
        self.texts.extend(
            (first..)
                .zip(&messages)
                .filter_map(|(index, message)| IndexedText::new(message, index)),
        );
        let base = message_base(line, offset);
        match line.entry() {
            Some(Entry::Prompt { text }) if count > 0 => {
                let id = format!("{base}:0");
                self.last_prompt = Some((id.clone(), first));
                let here = Place {
                    id: &id,
                    index: first,
                    at,
                };
                for url in urls_in(&text) {
                    self.push(link_event(Sender::User, LinkAction::Linked, &url, &here));
                }
                for raw in line.raw_texts() {
                    for path in opened_files(raw) {
                        self.push(file_event(
                            Sender::User,
                            LinkAction::Opened,
                            &path,
                            cwd,
                            &here,
                        ));
                    }
                }
                for mention in mentions_in(&text) {
                    let path = resolve(&mention, cwd);
                    let action = if is_attachment(&mention) {
                        LinkAction::Attached
                    } else {
                        LinkAction::Mentioned
                    };
                    let mut event = file_event(Sender::User, action, &path, cwd, &here);
                    if action == LinkAction::Attached {
                        event.name = attachment_name(&mention);
                    }
                    self.push(event);
                }
                let images = line.image_count();
                for n in 1..=images {
                    self.push(Event {
                        kind: LinkKind::Image,
                        sender: Sender::User,
                        action: LinkAction::Attached,
                        name: if images == 1 {
                            tr!("Image collée").to_string()
                        } else {
                            tr!("Image collée {0}", n)
                        },
                        target: String::new(),
                        open: None,
                        at,
                        message_id: id.clone(),
                        message_index: first,
                        added: 0,
                        removed: 0,
                        failed: false,
                        done: false,
                    });
                }
            }
            Some(Entry::Assistant { texts, tools, .. }) => {
                for (rank, text) in texts.iter().enumerate() {
                    let id = format!("{base}:{rank}");
                    let here = Place {
                        id: &id,
                        index: first + rank as u64,
                        at,
                    };
                    for url in urls_in(text) {
                        self.push(link_event(Sender::Claude, LinkAction::Linked, &url, &here));
                    }
                    for path in image_paths_in(text, cwd) {
                        self.push(file_event(
                            Sender::Claude,
                            LinkAction::Linked,
                            &path,
                            cwd,
                            &here,
                        ));
                    }
                }
                for (rank, call) in tools.iter().enumerate() {
                    let rank = texts.len() + rank;
                    let id = format!("{base}:{rank}");
                    let here = Place {
                        id: &id,
                        index: first + rank as u64,
                        at,
                    };
                    if let Some(event) = tool_event(call, cwd, &here) {
                        let index = self.events.len();
                        self.events.push(event);
                        if let Some(call_id) = &call.id {
                            self.pending.insert(call_id.clone(), index);
                        }
                    }
                }
            }
            _ => {}
        }
        self.messages += count;
    }

    /// A tool's result: a write tells whether it created the file, an edit its real lines,
    /// an error that nothing happened.
    fn take_results(&mut self, line: &Line) {
        let outputs = line.tool_outputs();
        if outputs.is_empty() {
            return;
        }
        let single = outputs.len() == 1;
        for output in outputs {
            let Some(index) = self.pending.remove(&output.tool_use_id) else {
                continue;
            };
            let event = &mut self.events[index];
            if output.is_error {
                event.failed = true;
                continue;
            }
            event.done = true;
            let kind = line
                .tool_use_result
                .as_ref()
                .and_then(|r| r.kind.as_deref());
            if single && event.action == LinkAction::Written {
                match kind {
                    Some("create") => event.action = LinkAction::Created,
                    Some(_) => event.action = LinkAction::Edited,
                    None => {}
                }
            }
            if !output.patch.is_empty() {
                let lines = output.patch.iter().flat_map(|h| h.lines.iter());
                let (added, removed) = lines.fold((0, 0), |(a, r), l| {
                    if l.starts_with('+') {
                        (a + 1, r)
                    } else if l.starts_with('-') {
                        (a, r + 1)
                    } else {
                        (a, r)
                    }
                });
                event.added = added;
                event.removed = removed;
            }
        }
        // A result never comes: keep the map small.
        if self.pending.len() > 10_000 {
            self.pending.clear();
        }
    }

    /// A file the user mentioned with `@`: Claude Code adds it on a line of its own, after
    /// the prompt.
    fn take_attachment(&mut self, line: &Line, at: i64, cwd: Option<&Path>) {
        let Some(attachment) = &line.attachment else {
            return;
        };
        if !matches!(attachment.kind.as_deref(), Some("file" | "directory")) {
            return;
        }
        let Some(path) = attachment.filename.as_deref().filter(|p| !p.is_empty()) else {
            return;
        };
        let Some((id, index)) = self.last_prompt.clone() else {
            return;
        };
        // Already counted from the prompt's text.
        if self
            .events
            .iter()
            .rev()
            .take_while(|e| e.message_id == id)
            .any(|e| e.target == path)
        {
            return;
        }
        let shown = attachment.display_path.as_deref().unwrap_or(path);
        let attached = shown.starts_with(ATTACHMENTS_FOLDER) || path.contains(ATTACHMENTS_FOLDER);
        let here = Place { id: &id, index, at };
        let mut event = file_event(
            Sender::User,
            if attached {
                LinkAction::Attached
            } else {
                LinkAction::Mentioned
            },
            path,
            cwd,
            &here,
        );
        if attached {
            event.name = attachment_name(shown);
        }
        self.push(event);
    }

    fn push(&mut self, event: Event) {
        // The same address twice in one message counts once.
        let repeated = self.events.iter().rev().take(16).any(|e| {
            e.message_id == event.message_id
                && e.target == event.target
                && e.action == event.action
                && !e.target.is_empty()
        });
        if !repeated {
            self.events.push(event);
        }
    }

    fn changes(&self) -> ConversationChanges {
        let files = changes::by_file(
            self.events
                .iter()
                .filter(|e| e.done && e.sender == Sender::Claude)
                .filter(|e| {
                    matches!(
                        e.action,
                        LinkAction::Edited | LinkAction::Created | LinkAction::Written
                    )
                })
                .map(|e| Change {
                    name: &e.name,
                    path: &e.target,
                    created: e.action == LinkAction::Created,
                    added: e.added,
                    removed: e.removed,
                    at: e.at,
                    message_id: &e.message_id,
                    messages_from_end: self.messages.saturating_sub(e.message_index),
                }),
        );
        ConversationChanges {
            added: files.iter().map(|f| f.added).sum(),
            removed: files.iter().map(|f| f.removed).sum(),
            files,
            complete: self.start == 0,
        }
    }

    fn links(&self, filter: LinkFilter) -> ConversationLinks {
        let listed = || self.events.iter().filter(|e| !e.failed && shown(e));
        let agent = self.format.agent();
        let all = merged(listed(), self.messages, agent);
        let files = all.iter().filter(|l| l.kind != LinkKind::Link).count() as u32;
        let links = all.iter().filter(|l| l.kind == LinkKind::Link).count() as u32;
        let items = match filter {
            LinkFilter::All => all.clone(),
            _ => merged(
                listed().filter(|e| wanted(filter, e.kind)),
                self.messages,
                agent,
            ),
        };
        ConversationLinks {
            total: all.len() as u32,
            items,
            files,
            links,
            message_count: self.messages,
            complete: self.start == 0,
        }
    }
}

/// What the list shows: what Claude put in front of the user. The addresses in his answers, and
/// the images he named, looked at or made; not his other files, his web reading, nor what the
/// user joined.
fn shown(event: &Event) -> bool {
    event.sender == Sender::Claude
        && match event.kind {
            LinkKind::Image => true,
            LinkKind::Link => event.action == LinkAction::Linked,
            LinkKind::File => false,
        }
}

fn wanted(filter: LinkFilter, kind: LinkKind) -> bool {
    match filter {
        LinkFilter::All => true,
        LinkFilter::Files => kind != LinkKind::Link,
        LinkFilter::Links => kind == LinkKind::Link,
    }
}

/// The events as items: those that follow each other on the same thing, the same way, make
/// one.
fn merged<'a>(
    events: impl Iterator<Item = &'a Event>,
    messages: u64,
    agent: AgentKind,
) -> Vec<ChatLink> {
    let mut items: Vec<(ChatLink, u32, u32)> = Vec::new();
    for event in events {
        if let Some((last, added, removed)) = items.last_mut() {
            let same = last.sender == event.sender
                && last.kind == event.kind
                && last.action == event.action
                && last.target == event.target
                && !event.target.is_empty()
                && event.action != LinkAction::Created;
            if same {
                last.count += 1;
                *added += event.added;
                *removed += event.removed;
                last.label = label(last.kind, last.action, last.count, *added, *removed);
                continue;
            }
        }
        items.push((
            ChatLink {
                kind: event.kind,
                sender: event.sender,
                action: event.action,
                name: event.name.clone(),
                target: event.target.clone(),
                open: event.open.clone(),
                label: label(event.kind, event.action, 1, event.added, event.removed),
                sender_label: match event.sender {
                    Sender::User => tr!("Moi"),
                    Sender::Claude => agent.speaker(),
                }
                .to_string(),
                at: event.at,
                time: if event.at > 0 {
                    present::clock(event.at)
                } else {
                    String::new()
                },
                message_id: event.message_id.clone(),
                messages_from_end: messages.saturating_sub(event.message_index),
                count: 1,
            },
            event.added,
            event.removed,
        ));
    }
    items.into_iter().map(|(item, _, _)| item).collect()
}

/// « Lu », « Lu 3 fois », « Modifié · +42 −9 », « Créé », « Image », « Vue », « Lien ».
pub fn label(kind: LinkKind, action: LinkAction, count: u32, added: u32, removed: u32) -> String {
    let word = match action {
        LinkAction::Read if kind == LinkKind::Image => tr!("Vue"),
        LinkAction::Read => tr!("Lu"),
        LinkAction::Edited => tr!("Modifié"),
        LinkAction::Created => tr!("Créé"),
        LinkAction::Written => tr!("Écrit"),
        LinkAction::Mentioned => tr!("Mentionné"),
        LinkAction::Attached if kind == LinkKind::Image => tr!("Image"),
        LinkAction::Attached => tr!("Fichier joint"),
        LinkAction::Opened => tr!("Ouvert dans l'éditeur"),
        LinkAction::Fetched => tr!("Page lue"),
        LinkAction::Searched => tr!("Recherche web"),
        LinkAction::Linked if kind == LinkKind::Image => tr!("Image"),
        LinkAction::Linked => tr!("Lien"),
    };
    let mut text = word.to_string();
    if count > 1 {
        text = tr!("{0} {1} fois", word, count);
    }
    if action == LinkAction::Edited && added + removed > 0 {
        let mut parts = Vec::new();
        if added > 0 {
            parts.push(format!("+{added}"));
        }
        if removed > 0 {
            parts.push(format!("−{removed}"));
        }
        text.push_str(" · ");
        text.push_str(&parts.join(" "));
    }
    text
}

/// Where an event happened: its message, the message's rank, the line's time.
struct Place<'a> {
    id: &'a str,
    index: u64,
    at: i64,
}

fn file_event(
    sender: Sender,
    action: LinkAction,
    path: &str,
    cwd: Option<&Path>,
    place: &Place,
) -> Event {
    Event {
        kind: if is_image_path(path) {
            LinkKind::Image
        } else {
            LinkKind::File
        },
        sender,
        action,
        name: short_path(path, cwd),
        target: path.to_string(),
        open: Some(path.to_string()),
        at: place.at,
        message_id: place.id.to_string(),
        message_index: place.index,
        added: 0,
        removed: 0,
        failed: false,
        done: false,
    }
}

fn link_event(sender: Sender, action: LinkAction, url: &str, place: &Place) -> Event {
    Event {
        kind: LinkKind::Link,
        sender,
        action,
        name: crate::util::truncate(&url_name(url), NAME_CHARS),
        target: url.to_string(),
        open: Some(url.to_string()),
        at: place.at,
        message_id: place.id.to_string(),
        message_index: place.index,
        added: 0,
        removed: 0,
        failed: false,
        done: false,
    }
}

/// The event a tool call makes, if it touches a file or the web.
fn tool_event(call: &ToolCall, cwd: Option<&Path>, place: &Place) -> Option<Event> {
    let field = |key: &str| {
        call.input
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let file = |key: &str, action: LinkAction| {
        field(key).map(|path| file_event(Sender::Claude, action, path, cwd, place))
    };
    match call.name.as_str() {
        "Read" => file("file_path", LinkAction::Read),
        "Edit" | "MultiEdit" => file("file_path", LinkAction::Edited).map(|mut event| {
            let lines = input_diff(call);
            event.added = lines.iter().filter(|l| l.starts_with('+')).count() as u32;
            event.removed = lines.iter().filter(|l| l.starts_with('-')).count() as u32;
            event
        }),
        "Write" => file("file_path", LinkAction::Written).map(|mut event| {
            event.added = field("content").map_or(0, |c| c.lines().count() as u32);
            event
        }),
        "NotebookEdit" => file("notebook_path", LinkAction::Edited),
        "WebFetch" => {
            field("url").map(|url| link_event(Sender::Claude, LinkAction::Fetched, url, place))
        }
        "WebSearch" => field("query").map(|query| {
            let mut event = link_event(Sender::Claude, LinkAction::Searched, query, place);
            event.name = crate::util::truncate(query, NAME_CHARS);
            event.open = None;
            event
        }),
        _ => None,
    }
}

/// The addresses in a text (`http://`, `https://`), in order, each once. Markdown around
/// them (`[texte](…)`, `<…>`, closing punctuation) is left out.
pub fn urls_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(start) = ["https://", "http://"]
        .iter()
        .filter_map(|scheme| rest.find(scheme))
        .min()
    {
        let tail = &rest[start..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`' | '\'' | '|'))
            .unwrap_or(tail.len());
        let url = trim_url(&tail[..end]);
        let scheme_only = url.trim_end_matches('/').ends_with(':');
        if !scheme_only && url.len() > "https://".len() && !found.iter().any(|f| f == url) {
            found.push(url.to_string());
        }
        rest = &tail[end.max(1)..];
    }
    found
}

/// Without the punctuation that closes the sentence or the Markdown around the address; a
/// closing bracket stays when the address opened it (`…/Rust_(langage)`).
fn trim_url(url: &str) -> &str {
    let mut url = url;
    loop {
        let Some(last) = url.chars().last() else {
            return url;
        };
        let unbalanced = |open: char, close: char| {
            last == close && url.matches(close).count() > url.matches(open).count()
        };
        let trailing = matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '*' | '_')
            || unbalanced('(', ')')
            || unbalanced('[', ']')
            || unbalanced('{', '}');
        if !trailing {
            return url;
        }
        url = &url[..url.len() - last.len_utf8()];
    }
}

/// The images an answer names by path (`renders/accueil.png`, `` `~/Desktop/capture.png` ``,
/// `[aperçu](docs/aperçu.png)`), made absolute, in order, each once. Only files that exist: a
/// path in a sentence is often an example.
pub fn image_paths_in(text: &str, cwd: Option<&Path>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let tokens = text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>' | '|' | ','
            )
    });
    for token in tokens {
        let token = token.trim_end_matches(['.', ':', ';', '!', '?', '*', '_']);
        if token.contains("://") || !token.contains('/') || !is_image_path(token) {
            continue;
        }
        let path = match token.strip_prefix("~/") {
            Some(rest) => match std::env::var_os("HOME") {
                Some(home) => Path::new(&home).join(rest).to_string_lossy().into_owned(),
                None => continue,
            },
            None => resolve(token, cwd),
        };
        if !found.contains(&path) && Path::new(&path).is_file() {
            found.push(path);
        }
    }
    found
}

/// `https://www.prisma.io/docs/` → `prisma.io/docs`.
pub fn url_name(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.trim_end_matches('/').to_string()
}

/// The files the editor said were open (`<ide_opened_file>The user opened the file /a/b.ts in
/// the IDE…</ide_opened_file>`).
fn opened_files(text: &str) -> Vec<String> {
    const OPEN: &str = "<ide_opened_file>";
    let mut files = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        let inner = &rest[start + OPEN.len()..];
        let end = inner.find("</ide_opened_file>").unwrap_or(inner.len());
        let body = &inner[..end];
        let path = body
            .split_once("opened the file ")
            .and_then(|(_, after)| after.split_once(" in the IDE"))
            .map(|(path, _)| path.trim());
        if let Some(path) = path.filter(|p| !p.is_empty()) {
            if !files.iter().any(|f| f == path) {
                files.push(path.to_string());
            }
        }
        rest = &inner[end..];
    }
    files
}

/// The paths mentioned with `@` in a prompt: `@src/a.ts`, `@"dossier avec espaces/a.md"`. An
/// address (`user@host`) or a lone `@` is not one.
pub fn mentions_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (i, &(byte, c)) in chars.iter().enumerate() {
        if c != '@' {
            continue;
        }
        let after_space = i == 0 || chars[i - 1].1.is_whitespace();
        if !after_space {
            continue;
        }
        let rest = &text[byte + 1..];
        let path = if let Some(quoted) = rest.strip_prefix('"') {
            quoted.split_once('"').map(|(p, _)| p.to_string())
        } else {
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ')' | '(' | '`'))
                .unwrap_or(rest.len());
            let token = rest[..end].trim_end_matches(['.', ':', '!', '?']);
            // A path has a dot or a slash; `@claude` is a name.
            (token.contains('/') || token.contains('.')).then(|| token.to_string())
        };
        if let Some(path) = path.filter(|p| !p.is_empty() && !p.contains("://")) {
            if !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

/// A mention's path made absolute against the session's folder.
pub(crate) fn resolve(mention: &str, cwd: Option<&Path>) -> String {
    let path = Path::new(mention);
    match cwd {
        Some(cwd) if path.is_relative() => cwd.join(path).to_string_lossy().into_owned(),
        _ => mention.to_string(),
    }
}

/// Mirador copied it into the project to join it: `.mirador/attachments/…`, from the session's
/// folder or by its full path.
pub(crate) fn is_attachment(mention: &str) -> bool {
    let mention = mention.replace('\\', "/");
    mention
        .split_once(ATTACHMENTS_FOLDER)
        .is_some_and(|(before, name)| {
            (before.is_empty() || before.ends_with('/')) && name.len() > 1 && name.starts_with('/')
        })
}

/// `.mirador/attachments/20261207-174101-capture-planning.png` → `capture-planning.png`.
pub(crate) fn attachment_name(path: &str) -> String {
    let file = path.rsplit(std::path::is_separator).next().unwrap_or(path);
    let mut parts = file.splitn(3, '-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(day), Some(time), Some(name))
            if day.len() == 8
                && time.len() == 6
                && day.chars().chain(time.chars()).all(|c| c.is_ascii_digit()) =>
        {
            name.to_string()
        }
        _ => file.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversation::MessageReader;
    use crate::transcript::tests::{assistant, user};
    use serde_json::json;
    use std::io::Write;

    fn transcript(lines: &[String]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        file
    }

    fn result(id: &str, at: &str, kept: Value, is_error: bool) -> String {
        json!({"type": "user", "isSidechain": false, "uuid": format!("r-{at}"), "timestamp": at,
               "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": id,
                           "content": "ok", "is_error": is_error}]},
               "toolUseResult": kept, "cwd": "/w/app", "sessionId": "s1"})
        .to_string()
    }

    fn conversation() -> Vec<String> {
        vec![
            user(
                "Les créneaux doivent suivre https://example.com/regles-livraison. Voir @src/planning/rules.ts",
                "2026-12-01T10:00:00.000Z",
            ),
            json!({"type": "attachment", "uuid": "att-1", "timestamp": "2026-12-01T10:00:00.100Z",
                   "attachment": {"type": "file", "filename": "/w/app/src/planning/rules.ts",
                                  "displayPath": "src/planning/rules.ts",
                                  "content": {"type": "text", "file": {"content": "long"}}}})
            .to_string(),
            assistant(
                json!([{"type": "text", "text": "Je lis les créneaux."},
                       {"type": "tool_use", "id": "t1", "name": "Read", "input": {"file_path": "/w/app/src/slots.ts"}},
                       {"type": "tool_use", "id": "t2", "name": "Read", "input": {"file_path": "/w/app/src/slots.ts"}}]),
                "tool_use",
                "2026-12-01T10:00:02.000Z",
            ),
            result(
                "t1",
                "2026-12-01T10:00:03.000Z",
                json!({"type": "text"}),
                false,
            ),
            assistant(
                json!([{"type": "tool_use", "id": "t3", "name": "Edit", "input": {
                           "file_path": "/w/app/src/slots.ts", "old_string": "a\nb", "new_string": "a\nc\nd"}},
                       {"type": "tool_use", "id": "t4", "name": "Write", "input": {
                           "file_path": "/w/app/src/rounding.test.ts", "content": "x\ny"}},
                       {"type": "tool_use", "id": "t5", "name": "Write", "input": {
                           "file_path": "/w/app/src/absent.ts", "content": "z"}},
                       {"type": "tool_use", "id": "t6", "name": "WebFetch", "input": {
                           "url": "https://www.prisma.io/docs/orm/prisma-migrate", "prompt": "?"}}]),
                "tool_use",
                "2026-12-01T10:00:04.000Z",
            ),
            result(
                "t4",
                "2026-12-01T10:00:05.000Z",
                json!({"type": "create", "filePath": "/w/app/src/rounding.test.ts"}),
                false,
            ),
            result("t5", "2026-12-01T10:00:05.500Z", json!("Error"), true),
            assistant(
                json!([{"type": "text", "text": "PR ouverte : [#91](https://github.com/vallon/tournees-api/pull/91)."}]),
                "end_turn",
                "2026-12-01T10:00:06.000Z",
            ),
        ]
    }

    #[test]
    fn lists_links_and_files_in_order() {
        let file = transcript(&conversation());
        let mut reader = LinkReader::default();
        let links = reader
            .read(file.path(), Some(Path::new("/w/app")), LinkFilter::All)
            .unwrap();
        let shape: Vec<(&str, &str, &str)> = links
            .items
            .iter()
            .map(|l| (l.sender_label.as_str(), l.name.as_str(), l.label.as_str()))
            .collect();
        // Only what Claude showed: the address in his answer. The user's link and mention,
        // the code read and changed, the page fetched are not listed.
        assert_eq!(
            shape,
            vec![("Claude", "github.com/vallon/tournees-api/pull/91", "Lien")]
        );
        assert_eq!((links.total, links.files, links.links), (1, 0, 1));
        assert!(links.complete);
        // The failed write (t5) is not listed.
        assert_eq!(
            links.items[0].open.as_deref(),
            Some("https://github.com/vallon/tournees-api/pull/91")
        );

        // Each item names the thread's message, and how far from the end it is.
        let messages = MessageReader::default()
            .read(file.path(), Some(Path::new("/w/app")), 100)
            .unwrap();
        assert_eq!(links.message_count, messages.len() as u64);
        for item in &links.items {
            let position = messages
                .iter()
                .position(|m| m.id == item.message_id)
                .unwrap_or_else(|| panic!("no message {}", item.message_id));
            assert_eq!(item.messages_from_end, (messages.len() - position) as u64);
        }

        let only_links = reader
            .read(file.path(), Some(Path::new("/w/app")), LinkFilter::Links)
            .unwrap();
        assert_eq!(only_links.items.len(), 1);
        let only_images = reader
            .read(file.path(), Some(Path::new("/w/app")), LinkFilter::Files)
            .unwrap();
        assert!(only_images.items.is_empty());
    }

    #[test]
    fn reads_what_was_appended_and_lists_the_images_claude_shows() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("renders")).unwrap();
        std::fs::write(folder.path().join("renders/accueil.png"), b"png").unwrap();
        let cwd = Some(folder.path());
        let mut file = transcript(&conversation());
        let mut reader = LinkReader::default();
        let before = reader.read(file.path(), cwd, LinkFilter::All).unwrap();
        // The user's pasted images and joined file: not listed.
        let pasted = json!({"type": "user", "uuid": "u-img", "timestamp": "2026-12-01T10:01:00.000Z",
            "origin": {"kind": "human"}, "imagePasteIds": [1],
            "message": {"role": "user", "content": [
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AAAA"}},
                {"type": "text", "text": "Comme sur la capture, et @.mirador/attachments/20261201-100100-planning-decembre.csv"}]}})
        .to_string();
        writeln!(file, "{pasted}").unwrap();
        let answer = assistant(
            json!([{"type": "text", "text": "Le rendu : `renders/accueil.png` (et `renders/absent.png`). L’artifact : https://claude.ai/artifact/abc."},
                   {"type": "tool_use", "id": "t9", "name": "Read", "input": {"file_path": "/w/app/renders/menu.png"}}]),
            "tool_use",
            "2026-12-01T10:01:05.000Z",
        );
        writeln!(file, "{answer}").unwrap();
        // Not finished yet: left for the next read.
        write!(file, "{{\"type\":\"assistant\"").unwrap();
        file.flush().unwrap();
        let after = reader.read(file.path(), cwd, LinkFilter::All).unwrap();
        let added: Vec<(&str, &str, &str)> = after.items[before.items.len()..]
            .iter()
            .map(|l| (l.sender_label.as_str(), l.name.as_str(), l.label.as_str()))
            .collect();
        assert_eq!(
            added,
            vec![
                ("Claude", "claude.ai/artifact/abc", "Lien"),
                ("Claude", "renders/accueil.png", "Image"),
                ("Claude", "/w/app/renders/menu.png", "Vue"),
            ]
        );
        assert_eq!(after.items.last().unwrap().messages_from_end, 1);
        let images = reader.read(file.path(), cwd, LinkFilter::Files).unwrap();
        assert_eq!(images.items.len(), 2);
        assert_eq!(images.files, 2);
    }

    /// Only what came back without an error: the edit still waiting (t3) and the write refused
    /// (t5) changed nothing; a second edit of a file counts with the first.
    #[test]
    fn lists_the_files_changed() {
        let mut lines = conversation();
        lines.push(assistant(
            json!([{"type": "tool_use", "id": "t7", "name": "Edit", "input": {
                       "file_path": "/w/app/src/slots.ts", "old_string": "a", "new_string": "b"}},
                   {"type": "tool_use", "id": "t8", "name": "Edit", "input": {
                       "file_path": "/w/app/src/slots.ts", "old_string": "c", "new_string": "d\ne"}},
                   {"type": "tool_use", "id": "t9", "name": "Write", "input": {
                       "file_path": "/tmp/essai.py", "content": "print()"}}]),
            "tool_use",
            "2026-12-01T10:01:00.000Z",
        ));
        for id in ["t7", "t8", "t9"] {
            lines.push(result(id, "2026-12-01T10:01:01.000Z", json!({}), false));
        }
        let file = transcript(&lines);
        let mut reader = LinkReader::default();
        let cwd = Some(Path::new("/w/app"));
        let changes = reader.changes(file.path(), cwd).unwrap();
        let shape: Vec<(&str, &str, u32, u32)> = changes
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.label.as_str(), f.added, f.removed))
            .collect();
        assert_eq!(
            shape,
            [
                ("src/slots.ts", "Modifié 2 fois", 3, 2),
                ("src/rounding.test.ts", "Créé", 2, 0),
            ]
        );
        assert_eq!((changes.added, changes.removed), (5, 2));
        assert!(changes.complete);
        // The latest change's message, where the thread finds it.
        let messages = MessageReader::default()
            .read(file.path(), cwd, 100)
            .unwrap();
        let latest = &changes.files[0];
        let index = messages.len() - latest.messages_from_end as usize;
        assert_eq!(messages[index].id, latest.message_id);
        assert_eq!(messages[index].tool_use_id.as_deref(), Some("t8"));
    }

    #[test]
    fn searches_the_whole_conversation() {
        let mut lines = conversation();
        lines.push(assistant(
            json!([{"type": "tool_use", "id": "t7", "name": "Bash", "input": {
                       "command": "pnpm vitest run", "description": "Run the unit tests"}}]),
            "tool_use",
            "2026-12-01T10:01:00.000Z",
        ));
        let file = transcript(&lines);
        let mut reader = LinkReader::default();
        let cwd = Some(Path::new("/w/app"));
        let mut hits = |query: &str| reader.search(file.path(), cwd, query).unwrap().hits;
        let messages = MessageReader::default()
            .read(file.path(), cwd, 100)
            .unwrap();
        // Without accents, in a prompt and in an answer.
        let found = hits("CRENEAUX");
        assert_eq!(found.len(), 2);
        for hit in &found {
            let message = &messages[messages.len() - hit.messages_from_end as usize];
            assert_eq!(message.id, hit.message_id);
            assert!(message.text.contains("créneaux"));
        }
        // A command, by what it does or by itself.
        assert_eq!(hits("unit tests"), hits("vitest"));
        assert_eq!(hits("vitest").len(), 1);
        assert!(hits("  ").is_empty());
        assert!(hits("introuvable").is_empty());
    }

    #[test]
    fn finds_addresses() {
        assert_eq!(
            urls_in(
                "Voir https://a.dev/x, puis (https://b.dev/y_(z)) et <https://c.dev>. **https://d.dev/e**"
            ),
            vec![
                "https://a.dev/x",
                "https://b.dev/y_(z)",
                "https://c.dev",
                "https://d.dev/e"
            ]
        );
        assert_eq!(
            urls_in("[doc](https://e.dev/doc) https://e.dev/doc"),
            vec!["https://e.dev/doc"]
        );
        assert!(urls_in("http:// et https://").is_empty());
        assert_eq!(url_name("https://www.prisma.io/docs/"), "prisma.io/docs");
    }

    #[test]
    fn finds_mentions() {
        assert_eq!(
            mentions_in(
                "Lis @src/a.ts et @\"docs/mon fichier.md\", pas moi@exemple.fr ni @claude."
            ),
            vec!["src/a.ts", "docs/mon fichier.md"]
        );
        assert_eq!(
            attachment_name(".mirador/attachments/20261207-174101-capture.png"),
            "capture.png"
        );
        assert_eq!(attachment_name("notes.md"), "notes.md");
    }

    #[test]
    fn labels() {
        assert_eq!(
            label(LinkKind::File, LinkAction::Edited, 1, 42, 9),
            "Modifié · +42 −9"
        );
        assert_eq!(
            label(LinkKind::File, LinkAction::Read, 3, 0, 0),
            "Lu 3 fois"
        );
        assert_eq!(
            label(LinkKind::Image, LinkAction::Attached, 1, 0, 0),
            "Image"
        );
        assert_eq!(label(LinkKind::File, LinkAction::Created, 1, 0, 0), "Créé");
        crate::i18n::with_language(crate::i18n::Language::En, || {
            assert_eq!(
                label(LinkKind::File, LinkAction::Edited, 1, 42, 9),
                "Edited · +42 −9"
            );
            assert_eq!(
                label(LinkKind::File, LinkAction::Read, 3, 0, 0),
                "Read 3 times"
            );
        });
    }
}

#[cfg(test)]
mod live {
    /// The links of a long transcript of this machine, read as the chat does:
    /// `MIRADOR_LIVE_TRANSCRIPT=<path> cargo test --release -p mirador-core -- --ignored --nocapture live_links`.
    #[test]
    #[ignore]
    fn live_links() {
        let path = std::path::PathBuf::from(std::env::var("MIRADOR_LIVE_TRANSCRIPT").unwrap());
        let mut reader = super::LinkReader::default();
        let start = std::time::Instant::now();
        let links = reader.read(&path, None, super::LinkFilter::All).unwrap();
        println!(
            "first read: {} items ({} files, {} links), {} messages in {:?}",
            links.total,
            links.files,
            links.links,
            links.message_count,
            start.elapsed()
        );
        let start = std::time::Instant::now();
        reader.read(&path, None, super::LinkFilter::All).unwrap();
        println!("second read: {:?}", start.elapsed());
    }
}
