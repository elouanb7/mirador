//! A project's own status, read from the `STATUS.md` at the root of its folder.
//!
//! The file is short and written by hand (or by Claude at the end of a task), with sections such
//! as « ## Fait récemment », « ## À valider par … », « ## Prochaine étape », « ## Bloquants ».
//! Reading is tolerant: any heading level, case and accents ignored, extra words after the
//! section name, unknown sections skipped, bullets or plain lines.
//!
//! « ## En cours : <tâche> » is a task under way, one checkbox per step (`- [ ]`, `- [x]`),
//! ticked by Claude as it goes: [`TaskProgress`]. The section is removed once the task is done.
//! Several sessions may work in the same repository, each with its own section: a file gives a
//! list of tasks, in its order (`task_owners` tells which session writes which).
//! [`StatusCache`] keeps each file as last read, read again only when its date changed.
//!
//! A workspace may have several folders (a `.code-workspace`, one repository per folder), each
//! with its own `STATUS.md`: [`folder_statuses`] reads them all, the most recently written first.

use crate::model::{SessionState, Snapshot};
use crate::util::mtime_ms;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const STATUS_FILE: &str = "STATUS.md";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectStatus {
    /// « Fait récemment ».
    pub done: Vec<String>,
    /// « À valider » : what the user has to check.
    pub to_validate: Vec<String>,
    /// « Prochaine étape », « Suite ».
    pub next: Vec<String>,
    /// « Bloquants ».
    pub blockers: Vec<String>,
    /// Last modification of the file, in milliseconds since the Unix epoch.
    pub updated_at: Option<i64>,
    /// Each « En cours : <tâche> » section, in the file's order: one per task under way (one
    /// per session when several work in the repository).
    #[serde(default)]
    pub tasks: Vec<TaskProgress>,
}

impl ProjectStatus {
    pub fn is_empty(&self) -> bool {
        self.done.is_empty()
            && self.to_validate.is_empty()
            && self.next.is_empty()
            && self.blockers.is_empty()
            && self.tasks.is_empty()
    }

    /// « 2 à valider · 1 bloquant » : what asks for the user, on a folded file; empty when
    /// nothing does.
    pub fn counts_label(&self) -> String {
        let mut parts = Vec::new();
        if !self.to_validate.is_empty() {
            parts.push(tr!("{0} à valider", self.to_validate.len()));
        }
        match self.blockers.len() {
            0 => {}
            n => parts.push(trn!(n, "{0} bloquant", "{0} bloquants")),
        }
        parts.join(" · ")
    }
}

/// The `STATUS.md` of one folder of a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderStatus {
    pub folder: PathBuf,
    pub status: ProjectStatus,
}

/// The `STATUS.md` of each of a workspace's folders (`read` reads one), the most recently
/// written first, the folders' order for the same date; folders without one are left out.
pub fn folder_statuses<P: AsRef<Path>>(
    folders: &[P],
    read: impl Fn(&Path) -> Option<ProjectStatus>,
) -> Vec<FolderStatus> {
    let mut statuses: Vec<FolderStatus> = folders
        .iter()
        .map(AsRef::as_ref)
        .filter_map(|folder| {
            read(folder).map(|status| FolderStatus {
                folder: folder.to_path_buf(),
                status,
            })
        })
        .collect();
    // Stable: the same date keeps the folders' order; no date goes last.
    statuses.sort_by_key(|s| std::cmp::Reverse(s.status.updated_at));
    statuses
}

/// The deepest of `folders` that holds `cwd`, whole names only (`~/code/app` does not hold
/// `~/code/application`).
pub fn folder_holding<'a, P: AsRef<Path>>(folders: &'a [P], cwd: &Path) -> Option<&'a Path> {
    folders
        .iter()
        .map(AsRef::as_ref)
        .filter(|folder| cwd.starts_with(folder))
        .max_by_key(|folder| folder.components().count())
}

/// The folder whose task a session working in `cwd` shows: the deepest of the workspace's
/// `folders` holding it, when its `STATUS.md` has a task; else the first of `with_task` (the
/// folders whose file has one, most recently written first).
pub fn task_folder_for<'a, P: AsRef<Path>>(
    folders: &[P],
    with_task: &[&'a Path],
    cwd: &Path,
) -> Option<&'a Path> {
    folder_holding(folders, cwd)
        .and_then(|own| with_task.iter().find(|folder| **folder == own).copied())
        .or_else(|| with_task.first().copied())
}

/// « + 1 autre tâche en cours », « + 2 autres tâches en cours »; `None` for none.
pub fn other_tasks_label(count: usize) -> Option<String> {
    match count {
        0 => None,
        n => Some(trn!(
            n,
            "+ {0} autre tâche en cours",
            "+ {0} autres tâches en cours"
        )),
    }
}

/// « 1 tâche en cours », « 3 tâches en cours »; `None` for none.
pub fn tasks_label(count: usize) -> Option<String> {
    match count {
        0 => None,
        n => Some(trn!(n, "{0} tâche en cours", "{0} tâches en cours")),
    }
}

/// A task of a workspace, as [`tasks_for_session`] sees it: the folder whose `STATUS.md` holds
/// it, and the session that writes it when one is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskPlace<'a> {
    pub folder: &'a Path,
    pub owner: Option<&'a str>,
}

/// The tasks a session's chat shows, as indices into `tasks`: the sections it writes. Without
/// any, a section nobody is known to write may be its own (written by `sed`, by hand, or
/// before Mirador): the only one of the folder holding its `cwd`, else the workspace's only
/// one. Two candidates or more: none, rather than another session's task.
pub fn tasks_for_session<P: AsRef<Path>>(
    folders: &[P],
    tasks: &[TaskPlace],
    session_id: &str,
    cwd: &Path,
) -> Vec<usize> {
    let own: Vec<usize> = (0..tasks.len())
        .filter(|&i| tasks[i].owner == Some(session_id))
        .collect();
    if !own.is_empty() {
        return own;
    }
    let unowned: Vec<usize> = (0..tasks.len())
        .filter(|&i| tasks[i].owner.is_none())
        .collect();
    let home = folder_holding(folders, cwd);
    let at_home: Vec<usize> = unowned
        .iter()
        .copied()
        .filter(|&i| Some(tasks[i].folder) == home)
        .collect();
    match (at_home.len(), unowned.len()) {
        (1, _) => at_home,
        (0, 1) => unowned,
        _ => Vec::new(),
    }
}

/// « ## En cours : Renommer les sessions » and its checklist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskProgress {
    /// The task, after « : », « — » or « - » in the heading; empty when it names none.
    pub title: String,
    /// In the file's order.
    pub steps: Vec<TaskStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskStep {
    pub text: String,
    /// `- [x]` or `- [X]`; a line without a checkbox is not done.
    pub done: bool,
}

impl TaskProgress {
    pub fn done_count(&self) -> usize {
        self.steps.iter().filter(|step| step.done).count()
    }

    pub fn total(&self) -> usize {
        self.steps.len()
    }

    /// « 3/7 ».
    pub fn label(&self) -> String {
        format!("{}/{}", self.done_count(), self.total())
    }

    /// « 3 étapes faites sur 7 », « 1 étape faite sur 4 ».
    pub fn steps_label(&self) -> String {
        trn!(
            self.done_count(),
            "{0} étape faite sur {1}",
            "{0} étapes faites sur {1}",
            self.total()
        )
    }

    /// « Renommer les sessions · 3 étapes faites sur 7 », the steps alone without a title.
    pub fn summary_label(&self) -> String {
        if self.title.is_empty() {
            self.steps_label()
        } else {
            format!("{} · {}", self.title, self.steps_label())
        }
    }
}

/// Reads `<folder>/STATUS.md`. `None` when the file is missing or unreadable.
pub fn read_project_status(folder: &Path) -> Option<ProjectStatus> {
    let path = folder.join(STATUS_FILE);
    let text = std::fs::read_to_string(&path).ok()?;
    Some(ProjectStatus {
        updated_at: mtime_ms(&path),
        ..parse_project_status(&text)
    })
}

/// How long [`StatusCache::get`] trusts what it read before it looks at the file's date again.
pub const STATUS_MAX_AGE_MS: i64 = 10_000;

/// Each folder's `STATUS.md` as last read. A file is read again only when its date or its size
/// changed: looking at them costs one `stat`, not a read. The server checks those of the
/// workspaces at work every few seconds ([`StatusCache::check`]); the others are looked at
/// when the apps ask, at most every [`STATUS_MAX_AGE_MS`].
#[derive(Debug, Default)]
pub struct StatusCache {
    entries: HashMap<PathBuf, CacheEntry>,
    /// The folders the server watches ([`watched_folders`]) and when they were listed.
    watched: Vec<PathBuf>,
    watched_at: Option<i64>,
}

#[derive(Debug)]
struct CacheEntry {
    /// When the file's date was last looked at (milliseconds).
    checked_at: i64,
    /// `None`: no file (or none readable).
    stamp: Option<FileStamp>,
    status: Option<ProjectStatus>,
}

/// What says a file changed without reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: SystemTime,
    len: u64,
}

impl FileStamp {
    fn of(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        Some(Self {
            modified: metadata.modified().ok()?,
            len: metadata.len(),
        })
    }

    fn millis(&self) -> Option<i64> {
        self.modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_millis() as i64)
    }
}

impl StatusCache {
    /// The status of `<folder>/STATUS.md`: as last read when it was looked at less than
    /// `max_age_ms` ago, else after a look at the file's date (read again if it changed).
    pub fn get(&mut self, folder: &Path, now: i64, max_age_ms: i64) -> Option<ProjectStatus> {
        match self.entries.get(folder) {
            Some(entry) if now - entry.checked_at < max_age_ms => entry.status.clone(),
            _ => {
                self.check(folder, now);
                self.entries.get(folder).and_then(|e| e.status.clone())
            }
        }
    }

    /// Looks at the file's date now and reads it again when it changed. True when what it says
    /// changed (the file appeared, went away, or was written).
    pub fn check(&mut self, folder: &Path, now: i64) -> bool {
        let path = folder.join(STATUS_FILE);
        // Taken before the read: a write during the read leaves a newer date, seen next time.
        let stamp = FileStamp::of(&path);
        if let Some(entry) = self.entries.get_mut(folder) {
            if entry.stamp == stamp {
                entry.checked_at = now;
                return false;
            }
        }
        let status = stamp.and_then(|stamp| {
            let text = std::fs::read_to_string(&path).ok()?;
            Some(ProjectStatus {
                updated_at: stamp.millis(),
                ..parse_project_status(&text)
            })
        });
        let entry = CacheEntry {
            checked_at: now,
            // Unreadable: tried again at the next look.
            stamp: stamp.filter(|_| status.is_some()),
            status,
        };
        // A folder never read had nothing to show.
        let changed = match self.entries.get(folder) {
            Some(old) => old.status != entry.status,
            None => entry.status.is_some(),
        };
        self.entries.insert(folder.to_path_buf(), entry);
        changed
    }

    /// Checks each folder (see [`check`](Self::check)); true when one changed.
    pub fn check_all<'a>(&mut self, folders: impl IntoIterator<Item = &'a Path>, now: i64) -> bool {
        let mut changed = false;
        for folder in folders {
            changed |= self.check(folder, now);
        }
        changed
    }

    /// Whether the folders to watch are to be listed again: every [`WATCH_LIST_MS`], so the
    /// server does not ask its store each time it looks at the files.
    pub fn watch_list_due(&self, now: i64) -> bool {
        self.watched_at
            .is_none_or(|at| now - at >= WATCH_LIST_MS || now < at)
    }

    pub fn set_watched(&mut self, folders: Vec<PathBuf>, now: i64) {
        self.watched = folders;
        self.watched_at = Some(now);
    }

    /// A hook came from `cwd`: when no watched folder holds it, a session may have started in
    /// another workspace, so the folders are listed again at the next look.
    pub fn note_hook(&mut self, cwd: &Path) {
        if !self.watched.iter().any(|folder| cwd.starts_with(folder)) {
            self.watched_at = None;
        }
    }

    /// Checks the folders last listed ([`set_watched`](Self::set_watched)); true when one
    /// changed.
    pub fn check_watched(&mut self, now: i64) -> bool {
        !self.check_watched_folders(now).is_empty()
    }

    /// The same, giving the folders whose file changed.
    pub fn check_watched_folders(&mut self, now: i64) -> Vec<PathBuf> {
        let folders = std::mem::take(&mut self.watched);
        let changed = folders
            .iter()
            .filter(|folder| self.check(folder, now))
            .cloned()
            .collect();
        self.watched = folders;
        changed
    }

    /// The status of `<folder>/STATUS.md` as last read, without looking at the file.
    pub fn cached(&self, folder: &Path) -> Option<&ProjectStatus> {
        self.entries.get(folder).and_then(|e| e.status.as_ref())
    }
}

/// How often the server looks at the `STATUS.md` of the workspaces at work.
pub const WATCH_INTERVAL_MS: u64 = 2_000;
/// How often it lists again which workspaces are at work.
pub const WATCH_LIST_MS: i64 = 10_000;
/// A session active this recently keeps its workspace's file watched: the last box Claude
/// ticks just before its turn ends is seen too.
const WATCH_RECENT_MS: i64 = 2 * 60 * 1000;

/// Every folder of each workspace at work (a session open and running or waiting, or active
/// in the last 2 minutes), where their `STATUS.md` are: the files the server watches.
pub fn watched_folders(snapshot: &Snapshot, now: i64) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for session in &snapshot.sessions {
        let at_work = session.ended_at.is_none()
            && matches!(session.state, SessionState::Running | SessionState::Waiting);
        if !at_work && now - session.last_activity_at > WATCH_RECENT_MS {
            continue;
        }
        let Some(workspace) = snapshot.workspace(session.workspace_id) else {
            continue;
        };
        for folder in &workspace.folders {
            if !folders.contains(folder) {
                folders.push(folder.clone());
            }
        }
    }
    folders
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Done,
    ToValidate,
    Next,
    Blockers,
    InProgress,
}

/// Normalized section names (see [`normalize`]), matched as the first words of a heading.
const SECTION_NAMES: [(Section, &[&str]); 5] = [
    (
        Section::Done,
        &["fait recemment", "fait", "termine", "recently done", "done"],
    ),
    (
        Section::ToValidate,
        &[
            "a valider",
            "a verifier",
            "a relire",
            "to validate",
            "to review",
            "to check",
        ],
    ),
    (
        Section::Next,
        &[
            "prochaine etape",
            "prochaines etapes",
            "etape suivante",
            "suite",
            "a suivre",
            "a faire",
            "next steps",
            "next step",
            "next",
            "todo",
        ],
    ),
    (
        Section::Blockers,
        &[
            "bloquants",
            "bloquant",
            "blocages",
            "blocage",
            "blockers",
            "blocker",
            "blocked",
        ],
    ),
    (
        Section::InProgress,
        &[
            "en cours",
            "tache en cours",
            "taches en cours",
            "travail en cours",
            "in progress",
            "current task",
            "wip",
        ],
    ),
];

/// Items that only say there is nothing (« Aucun », « RAS ») are left out.
const NOTHING: [&str; 19] = [
    "aucun",
    "aucune",
    "aucun bloquant",
    "aucun blocage",
    "pas de bloquant",
    "pas de blocage",
    "rien",
    "rien a signaler",
    "rien pour l instant",
    "rien pour le moment",
    "ras",
    "neant",
    "vide",
    "n a",
    "na",
    "none",
    "none yet",
    "nothing",
    "no blockers",
];

/// Reads the sections of a `STATUS.md`. `updated_at` is left empty.
pub fn parse_project_status(text: &str) -> ProjectStatus {
    parse_with_spans(text).0
}

/// Each « En cours » section of `text` and where it lies in it (bytes, from its heading to the
/// next heading), in the file's order.
pub fn task_sections(text: &str) -> Vec<(TaskProgress, std::ops::Range<usize>)> {
    let (status, spans) = parse_with_spans(text);
    status.tasks.into_iter().zip(spans).collect()
}

/// [`parse_project_status`], with the span of each task.
fn parse_with_spans(text: &str) -> (ProjectStatus, Vec<std::ops::Range<usize>>) {
    let mut status = ProjectStatus::default();
    let mut spans: Vec<std::ops::Range<usize>> = Vec::new();
    // Whether the last task's section is still open (its end not known yet).
    let mut task_open = false;
    let mut section: Option<Section> = None;
    let mut in_fence = false;
    // Whether the previous line was an item a wrapped line can continue.
    let mut can_continue = false;
    let mut offset = 0;

    for with_end in text.split_inclusive('\n') {
        let start = offset;
        offset += with_end.len();
        let raw = with_end.trim_end_matches(['\n', '\r']);
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            in_fence = !in_fence;
            can_continue = false;
            continue;
        }
        if in_fence || line.is_empty() || line.starts_with("<!--") {
            can_continue = false;
            continue;
        }
        let item = list_item(line);
        // A heading, or a plain line in bold that names a section (« **Bloquants :** »).
        let found = match heading(line) {
            Some(title) => Some((section_of(title, true), title)),
            None => item
                .is_none()
                .then(|| bold_section(line))
                .flatten()
                .map(|(found, title)| (Some(found), title)),
        };
        if let Some((found, title)) = found {
            if task_open {
                if let Some(span) = spans.last_mut() {
                    span.end = start;
                }
                task_open = false;
            }
            section = found;
            if found == Some(Section::InProgress) {
                // Each « En cours » heading is a task of its own.
                status.tasks.push(TaskProgress {
                    title: task_title(title),
                    steps: Vec::new(),
                });
                spans.push(start..text.len());
                task_open = true;
            }
            can_continue = false;
            continue;
        }
        let Some(current) = section else {
            continue;
        };
        let indented = raw.starts_with([' ', '\t']);
        match item {
            // A wrapped line of the previous item.
            None if indented && can_continue => continue_item(&mut status, current, line),
            _ => {
                let (text, done) = item.unwrap_or((line, false));
                if is_nothing(text) {
                    can_continue = false;
                } else {
                    push_item(&mut status, current, text, done);
                    can_continue = true;
                }
            }
        }
    }
    // « ## En cours » with neither a task nor a step says nothing.
    let mut index = 0;
    while index < status.tasks.len() {
        let task = &status.tasks[index];
        if task.title.is_empty() && task.steps.is_empty() {
            status.tasks.remove(index);
            spans.remove(index);
        } else {
            index += 1;
        }
    }
    (status, spans)
}

fn push_item(status: &mut ProjectStatus, section: Section, text: &str, done: bool) {
    let items = match section {
        Section::Done => &mut status.done,
        Section::ToValidate => &mut status.to_validate,
        Section::Next => &mut status.next,
        Section::Blockers => &mut status.blockers,
        Section::InProgress => {
            // Always after the task's heading: the section is the last task.
            if let Some(task) = status.tasks.last_mut() {
                task.steps.push(TaskStep {
                    text: text.to_string(),
                    done,
                });
            }
            return;
        }
    };
    items.push(text.to_string());
}

/// Joins a wrapped line to the last item of the section.
fn continue_item(status: &mut ProjectStatus, section: Section, line: &str) {
    let last = match section {
        Section::Done => status.done.last_mut(),
        Section::ToValidate => status.to_validate.last_mut(),
        Section::Next => status.next.last_mut(),
        Section::Blockers => status.blockers.last_mut(),
        Section::InProgress => status
            .tasks
            .last_mut()
            .and_then(|task| task.steps.last_mut())
            .map(|step| &mut step.text),
    };
    if let Some(last) = last {
        last.push(' ');
        last.push_str(line);
    }
}

/// The task a « En cours » heading names, after its first separator: « En cours : Renommer les
/// sessions » → `Renommer les sessions`, « 🚧 En cours — Dictée (2/5) » → `Dictée`. Empty when
/// nothing follows the section's name.
fn task_title(heading: &str) -> String {
    let names = section_names(Section::InProgress);
    let found = heading.char_indices().find_map(|(index, c)| {
        if !matches!(c, ':' | '—' | '–' | '-') {
            return None;
        }
        let name = normalize(&heading[..index]);
        let name = name.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ');
        names
            .contains(&name)
            .then(|| &heading[index + c.len_utf8()..])
    });
    let Some(title) = found else {
        return String::new();
    };
    let title = title.trim().trim_matches(['*', '_']).trim();
    without_count(title).to_string()
}

/// « Dictée (2/5) » → « Dictée »: the file's own count, the gauge says it.
fn without_count(title: &str) -> &str {
    let trimmed = title.trim_end_matches([')', ']']);
    let count_start = trimmed
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '/' || c == ' ')
        .len();
    let count = &trimmed[count_start..];
    let is_count = count.trim().split_once('/').is_some_and(|(done, total)| {
        !done.trim().is_empty()
            && !total.trim().is_empty()
            && done.trim().chars().all(|c| c.is_ascii_digit())
            && total.trim().chars().all(|c| c.is_ascii_digit())
    });
    if !is_count {
        return title;
    }
    let rest = trimmed[..count_start].trim_end();
    let rest = rest
        .strip_suffix(['(', '['])
        .unwrap_or(rest)
        .trim_end()
        .trim_end_matches(['·', '-', '—', '–', ':'])
        .trim_end();
    if rest.is_empty() { title } else { rest }
}

fn section_names(section: Section) -> &'static [&'static str] {
    SECTION_NAMES
        .iter()
        .find_map(|(s, names)| (*s == section).then_some(*names))
        .unwrap_or(&[])
}

/// The title of a Markdown heading (`#` to `######`, then a space), without its marks.
fn heading(line: &str) -> Option<&str> {
    let level = line.chars().take_while(|&c| c == '#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &line[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some(rest.trim().trim_end_matches('#').trim())
}

/// The section a title names. A heading may say more after the name (« À valider par Elouan »,
/// « Bloquants (2) »); a bold line only « par … » or « by … », as it could be an item in bold.
fn section_of(title: &str, heading: bool) -> Option<Section> {
    let title = normalize(title);
    // « 1. Fait », « 2 - Suite » : leading numbers are not part of the name.
    let title = title.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ');
    SECTION_NAMES.iter().find_map(|(section, names)| {
        names
            .iter()
            .any(|name| match title.strip_prefix(*name) {
                Some("") => true,
                Some(rest) => {
                    rest.starts_with(' ')
                        && (heading || rest.starts_with(" par ") || rest.starts_with(" by "))
                }
                None => false,
            })
            .then_some(*section)
    })
}

/// « **Fait récemment** », « __À valider :__ », « **En cours : Dictée** » : a whole line in bold
/// naming a section, with the text inside the marks.
fn bold_section(line: &str) -> Option<(Section, &str)> {
    let inner = ["**", "__"].iter().find_map(|mark| {
        let rest = line.strip_prefix(mark)?;
        // The colon may sit inside or outside the bold marks.
        let rest = rest.strip_suffix(':').unwrap_or(rest).trim_end();
        rest.strip_suffix(mark)
    })?;
    let inner = inner.trim();
    let section = section_of(inner.trim_end_matches(':'), false)
        // A task named after a separator: « En cours : Dictée ».
        .or_else(|| (!task_title(inner).is_empty()).then_some(Section::InProgress))?;
    Some((section, inner))
}

/// A list item's text and whether its box is ticked: `- [x] Fait` → (`Fait`, true); `- Fait`,
/// `- [ ] Fait` → not ticked. Bullets (`-`, `*`, `+`, `•`), numbers (« 1. », « 2) ») and a
/// bare checkbox (`[x] Fait`) start an item.
fn list_item(line: &str) -> Option<(&str, bool)> {
    let rest = if let Some(rest) = line
        .strip_prefix(['-', '*', '+', '•'])
        .filter(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
    {
        rest
    } else if checkbox(line).is_some() {
        line
    } else {
        // « 1. Item », « 2) Item ».
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        line[digits..]
            .strip_prefix(['.', ')'])
            .filter(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))?
    };
    let rest = rest.trim_start();
    Some(match checkbox(rest) {
        Some((done, text)) => (text.trim(), done),
        None => (rest.trim(), false),
    })
}

/// `[ ]`, `[x]`, `[X]` at the start of `text`, then a space or nothing: whether it is ticked,
/// and what follows.
fn checkbox(text: &str) -> Option<(bool, &str)> {
    [("[ ]", false), ("[x]", true), ("[X]", true)]
        .iter()
        .find_map(|(mark, done)| {
            let rest = text.strip_prefix(mark)?;
            (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some((*done, rest))
        })
}

fn is_nothing(item: &str) -> bool {
    let item = normalize(item);
    item.is_empty() || NOTHING.contains(&item.as_str())
}

/// Lower case, without accents, punctuation turned into single spaces: « À valider par
/// Elouan : » → `a valider par elouan`.
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => "a",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'î' | 'ï' | 'í' | 'ì' => "i",
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => "o",
            'ù' | 'û' | 'ü' | 'ú' => "u",
            'ç' => "c",
            'ÿ' => "y",
            'ñ' => "n",
            'œ' => "oe",
            'æ' => "ae",
            c if c.is_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => " ",
        };
        if plain == " " && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        out.push_str(plain);
    }
    out.truncate(out.trim_end().len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_the_usual_format() {
        let text = "# État du projet — étape 1, Vérifications
## Fait récemment
- Dépôt monté depuis le zip (`git init`, rien de commité).
- Testés sur ce Mac : décision `PermissionRequest`.
## À valider par Elouan
- Tests à la main dans Cursor.
## Prochaine étape
- Étape 2 : cœur Rust et pont.
## Bloquants
- Xcode 26 à installer avant l'étape 3.
";
        let status = parse_project_status(text);
        assert_eq!(
            status.done,
            strings(&[
                "Dépôt monté depuis le zip (`git init`, rien de commité).",
                "Testés sur ce Mac : décision `PermissionRequest`.",
            ])
        );
        assert_eq!(
            status.to_validate,
            strings(&["Tests à la main dans Cursor."])
        );
        assert_eq!(status.next, strings(&["Étape 2 : cœur Rust et pont."]));
        assert_eq!(
            status.blockers,
            strings(&["Xcode 26 à installer avant l'étape 3."])
        );
        assert_eq!(status.updated_at, None);
    }

    #[test]
    fn tolerates_heading_variants() {
        let text = "### FAIT RECEMMENT :
* Export CSV
# a valider
- [ ] Relire la PR #12
- [x] Tester l'import
## ✅ Suite
1. Brancher Linear
2) Écrire la doc
## Bloquants (2)
+ Accès au serveur de recette
";
        let status = parse_project_status(text);
        assert_eq!(status.done, strings(&["Export CSV"]));
        assert_eq!(
            status.to_validate,
            strings(&["Relire la PR #12", "Tester l'import"])
        );
        assert_eq!(status.next, strings(&["Brancher Linear", "Écrire la doc"]));
        assert_eq!(status.blockers, strings(&["Accès au serveur de recette"]));
    }

    #[test]
    fn plain_lines_unknown_sections_and_nothing() {
        let text = "Préambule hors section.
## Notes
- Ignoré : section inconnue.
## Prochaine étape
Étape 4 : fenêtre principale.
## Bloquants
- Aucun.
- RAS
- —
";
        let status = parse_project_status(text);
        assert!(status.done.is_empty());
        assert!(status.to_validate.is_empty());
        assert_eq!(status.next, strings(&["Étape 4 : fenêtre principale."]));
        assert!(status.blockers.is_empty());
    }

    #[test]
    fn joins_wrapped_lines_and_keeps_nested_items() {
        let text = "## Fait
- Une ligne longue
  qui continue ici.
  - Un sous-point.
- [ ]
- Dernier point.
";
        let status = parse_project_status(text);
        assert_eq!(
            status.done,
            strings(&[
                "Une ligne longue qui continue ici.",
                "Un sous-point.",
                "Dernier point.",
            ])
        );
    }

    #[test]
    fn bold_lines_and_code_fences() {
        let text = "**Fait récemment :**
- Import des sessions
```sh
# pas un titre
cargo test
```
__À valider__
- La fenêtre
**Fait le tri des imports**
## Next steps
- Ship it
";
        let status = parse_project_status(text);
        assert_eq!(status.done, strings(&["Import des sessions"]));
        // A bold item that starts like a section name stays an item.
        assert_eq!(
            status.to_validate,
            strings(&["La fenêtre", "**Fait le tri des imports**"])
        );
        assert_eq!(status.next, strings(&["Ship it"]));
    }

    #[test]
    fn does_not_mistake_words_for_sections() {
        // « Faites » is not « Fait », « #tag » is not a heading.
        let text = "## Faites vos jeux
- rien ici
#Suite
- toujours rien
";
        assert!(parse_project_status(text).is_empty());
    }

    #[test]
    fn reads_the_file_and_its_date() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_project_status(dir.path()), None);
        std::fs::write(dir.path().join(STATUS_FILE), "## Suite\n- Étape 5\n").unwrap();
        let status = read_project_status(dir.path()).unwrap();
        assert_eq!(status.next, strings(&["Étape 5"]));
        assert!(status.updated_at.is_some_and(|at| at > 0));
    }

    fn steps(items: &[(&str, bool)]) -> Vec<TaskStep> {
        items
            .iter()
            .map(|(text, done)| TaskStep {
                text: text.to_string(),
                done: *done,
            })
            .collect()
    }

    /// The file as Claude keeps it during a task: « En cours » first, the usual sections after.
    const DURING_A_TASK: &str = "# État du projet — 8 décembre : renommage des sessions
## En cours : Renommer les sessions
- [x] Cœur : colonne `custom_title` et migration
- [x] FFI : `rename_session`
- [X] Liste des sessions : champ de renommage
- [ ] Chat : titre modifiable dans l'en-tête
- [ ] App Tauri
- [ ] Aperçus en clair et en sombre
- [ ] Charte : une ligne dans le README
## Fait récemment
- [x] Mac : Vue d'ensemble qui ne défile plus toute seule.
- Tauri : onglets Clés API et Dictée.
## À valider par Elouan
- Encoche : accepter une demande quand il en reste d'autres.
## Prochaine étape
- Essai réel de l'app Tauri sous Windows et Linux.
## Bloquants
- Pas de machine Windows ni Linux pour l'essai réel.
";

    #[test]
    fn reads_the_task_in_progress() {
        let status = parse_project_status(DURING_A_TASK);
        let task = status.tasks.first().cloned().expect("« En cours »");
        assert_eq!(status.tasks.len(), 1);
        assert_eq!(task.title, "Renommer les sessions");
        assert_eq!(
            task.steps,
            steps(&[
                ("Cœur : colonne `custom_title` et migration", true),
                ("FFI : `rename_session`", true),
                ("Liste des sessions : champ de renommage", true),
                ("Chat : titre modifiable dans l'en-tête", false),
                ("App Tauri", false),
                ("Aperçus en clair et en sombre", false),
                ("Charte : une ligne dans le README", false),
            ])
        );
        assert_eq!(task.done_count(), 3);
        assert_eq!(task.total(), 7);
        assert_eq!(task.label(), "3/7");
        assert_eq!(task.steps_label(), "3 étapes faites sur 7");
        assert_eq!(
            task.summary_label(),
            "Renommer les sessions · 3 étapes faites sur 7"
        );
        // The other sections are read as before, their boxes left out.
        assert_eq!(
            status.done,
            strings(&[
                "Mac : Vue d'ensemble qui ne défile plus toute seule.",
                "Tauri : onglets Clés API et Dictée.",
            ])
        );
        assert_eq!(
            status.to_validate,
            strings(&["Encoche : accepter une demande quand il en reste d'autres."])
        );
        assert_eq!(
            status.next,
            strings(&["Essai réel de l'app Tauri sous Windows et Linux."])
        );
        assert_eq!(
            status.blockers,
            strings(&["Pas de machine Windows ni Linux pour l'essai réel."])
        );
    }

    #[test]
    fn without_a_task_in_progress() {
        // This repository's own file, between two tasks: no « En cours ».
        let text = "# État du projet — 8 décembre : retours fusionnés
## Fait récemment
- Mac : Vue d'ensemble qui ne défile plus toute seule.
- Vérifié après fusion : typecheck, vite, prettier, clippy.
## À valider par Elouan
- Encoche : accepter une demande quand il en reste d'autres, puis la dernière.
## Prochaine étape
- Essai réel de l'app Tauri sous Windows et Linux (micro, trousseau, `claude`).
## Bloquants
- Pas de machine Windows ni Linux pour l'essai réel.
";
        let status = parse_project_status(text);
        assert!(status.tasks.is_empty());
        assert_eq!(status.done.len(), 2);
        assert_eq!(status.to_validate.len(), 1);
        assert_eq!(status.next.len(), 1);
        assert_eq!(status.blockers.len(), 1);
        assert!(!status.is_empty());
    }

    #[test]
    fn task_title_after_any_separator() {
        for (heading, title) in [
            (
                "## En cours : Renommer les sessions",
                "Renommer les sessions",
            ),
            ("## En cours: Renommer", "Renommer"),
            (
                "## En cours — Pré-remplir la demande",
                "Pré-remplir la demande",
            ),
            ("## En cours – Dictée", "Dictée"),
            (
                "## En cours - Pré-remplir la demande",
                "Pré-remplir la demande",
            ),
            ("### 🚧 EN COURS : Jauge d'avancement", "Jauge d'avancement"),
            ("## Tâche en cours : Export CSV", "Export CSV"),
            ("## In progress: Ship the gauge", "Ship the gauge"),
            ("## 1. En cours : Linear", "Linear"),
            ("## En cours : **Linear**", "Linear"),
            ("## En cours : Dictée (2/5)", "Dictée"),
            ("## En cours : Dictée · 2/5", "Dictée"),
            ("## En cours : Étape 2/3 du plan", "Étape 2/3 du plan"),
            ("## En cours", ""),
            ("## En cours :", ""),
        ] {
            let text = format!("{heading}\n- [ ] Une étape\n");
            let task = parse_project_status(&text).tasks.first().cloned();
            assert_eq!(task.map(|t| t.title), Some(title.to_string()), "{heading}");
        }
    }

    #[test]
    fn steps_in_every_list_form() {
        let text = "## En cours : Formes de listes
- [ ] Tiret vide
- [x] Tiret coché
* [X] Étoile cochée en capitale
* [ ] Étoile vide
+ Plus sans case
1. [x] Numéro coché
2) Numéro sans case
[x] Case sans puce
- Une ligne longue
  qui continue ici.
  - [x] Une sous-étape
- [ ]
- Rien
Une ligne simple.
";
        let task = parse_project_status(text).tasks[0].clone();
        assert_eq!(
            task.steps,
            steps(&[
                ("Tiret vide", false),
                ("Tiret coché", true),
                ("Étoile cochée en capitale", true),
                ("Étoile vide", false),
                ("Plus sans case", false),
                ("Numéro coché", true),
                ("Numéro sans case", false),
                ("Case sans puce", true),
                ("Une ligne longue qui continue ici.", false),
                ("Une sous-étape", true),
                ("Une ligne simple.", false),
            ])
        );
        assert_eq!(task.label(), "5/11");
    }

    #[test]
    fn the_task_does_not_swallow_the_sections_after_it() {
        // « En cours » last, then a section of its own, an unknown heading and a bold one.
        let text = "## Fait
- Import des sessions
## En cours — Dictée
- [x] Capture du micro
- [ ] Relecture par Haiku
### Notes
- Ne compte pas.
## En cours
- [ ] Bouton du micro
**À valider :**
- La dictée en français
## Suite
- Brancher Wispr Flow
";
        let status = parse_project_status(text);
        assert_eq!(status.done, strings(&["Import des sessions"]));
        // Each « En cours » is a task of its own, the second one without a title.
        assert_eq!(status.tasks.len(), 2);
        assert_eq!(status.tasks[0].title, "Dictée");
        assert_eq!(
            status.tasks[0].steps,
            steps(&[("Capture du micro", true), ("Relecture par Haiku", false)])
        );
        assert_eq!(status.tasks[1].title, "");
        assert_eq!(status.tasks[1].steps, steps(&[("Bouton du micro", false)]));
        assert_eq!(status.to_validate, strings(&["La dictée en français"]));
        assert_eq!(status.next, strings(&["Brancher Wispr Flow"]));
    }

    /// Two sessions in the same repository, each with its section (the rule: the second one
    /// goes under the first).
    const TWO_TASKS: &str = "# État du projet
## En cours : Renommer les sessions
- [x] Cœur : colonne `custom_title`
- [ ] Chat : titre modifiable
## En cours : Jauge d'avancement (1/3)
- [x] Parseur
- [ ] FFI
- [ ] Aperçus
## Fait récemment
- Icône en couches.
";

    #[test]
    fn one_task_per_section_in_the_files_order() {
        let status = parse_project_status(TWO_TASKS);
        let titles: Vec<&str> = status.tasks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Renommer les sessions", "Jauge d'avancement"]);
        assert_eq!(status.tasks[0].label(), "1/2");
        assert_eq!(status.tasks[1].label(), "1/3");
        assert_eq!(status.done, strings(&["Icône en couches."]));
    }

    #[test]
    fn each_task_knows_where_it_lies() {
        let sections = task_sections(TWO_TASKS);
        assert_eq!(sections.len(), 2);
        let first = &TWO_TASKS[sections[0].1.clone()];
        assert!(first.starts_with("## En cours : Renommer les sessions\n"));
        assert!(first.ends_with("- [ ] Chat : titre modifiable\n"));
        let second = &TWO_TASKS[sections[1].1.clone()];
        assert!(second.starts_with("## En cours : Jauge"));
        assert!(second.ends_with("- [ ] Aperçus\n"));
        // The last section of a file runs to its end.
        let text = "## En cours : Seule\n- [ ] Une étape";
        assert_eq!(task_sections(text)[0].1, 0..text.len());
        // An empty section is left out, with its span.
        let text = "## En cours\n## En cours : Export\n- [ ] CSV\n";
        let sections = task_sections(text);
        assert_eq!(sections.len(), 1);
        assert_eq!(
            &text[sections[0].1.clone()],
            "## En cours : Export\n- [ ] CSV\n"
        );
    }

    #[test]
    fn an_old_section_without_boxes_stays_readable() {
        let text = "## En cours
- Refonte de la page d'accueil
- Export PDF
## Prochaine étape
- La suite
";
        let status = parse_project_status(text);
        let task = status.tasks[0].clone();
        assert_eq!(task.title, "");
        assert_eq!(
            task.steps,
            steps(&[
                ("Refonte de la page d'accueil", false),
                ("Export PDF", false)
            ])
        );
        assert_eq!(task.label(), "0/2");
        assert_eq!(task.summary_label(), "0 étape faite sur 2");
        assert_eq!(status.next, strings(&["La suite"]));
    }

    #[test]
    fn an_empty_task_section() {
        // Neither a title nor a step: nothing to show.
        assert_eq!(
            parse_project_status("## En cours\n- Rien\n## Suite\n- X\n").tasks,
            []
        );
        // A title alone is kept, without steps.
        let task = parse_project_status("## En cours : Tri des imports\n").tasks[0].clone();
        assert_eq!(task.title, "Tri des imports");
        assert!(task.steps.is_empty());
        assert_eq!(task.label(), "0/0");
        // In bold rather than as a heading.
        let task =
            parse_project_status("**En cours : Export**\n- [x] CSV\n- [ ] PDF\n").tasks[0].clone();
        assert_eq!(task.title, "Export");
        assert_eq!(task.label(), "1/2");
        // A word in a heading is not the section.
        assert_eq!(parse_project_status("## Encours\n- [ ] X\n").tasks, []);
    }

    #[test]
    fn the_cache_reads_a_file_again_only_when_it_changed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let path = folder.join(STATUS_FILE);
        let mut cache = StatusCache::default();
        // No file yet.
        assert_eq!(cache.get(folder, 0, STATUS_MAX_AGE_MS), None);
        assert!(!cache.check(folder, 1));

        std::fs::write(&path, "## En cours : Jauge\n- [ ] Cœur\n- [ ] FFI\n").unwrap();
        // Trusted within its age, though the file came.
        assert_eq!(cache.get(folder, 2, STATUS_MAX_AGE_MS), None);
        // A check sees it.
        assert!(cache.check(folder, 3));
        let task = cache
            .get(folder, 4, STATUS_MAX_AGE_MS)
            .unwrap()
            .tasks
            .first()
            .cloned();
        assert_eq!(task.map(|t| t.label()), Some("0/2".to_string()));
        // Nothing changed: no new read, nothing to tell.
        assert!(!cache.check(folder, 5));

        // Claude ticks a box: same size, a later date.
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        loop {
            std::fs::write(&path, "## En cours : Jauge\n- [x] Cœur\n- [ ] FFI\n").unwrap();
            if std::fs::metadata(&path).unwrap().modified().unwrap() != before {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Past its age, a look at the date finds the change.
        let status = cache.get(folder, 5 + STATUS_MAX_AGE_MS, STATUS_MAX_AGE_MS);
        assert_eq!(
            status
                .and_then(|s| s.tasks.first().cloned())
                .map(|t| t.label()),
            Some("1/2".to_string())
        );
        assert!(!cache.check(folder, 6 + STATUS_MAX_AGE_MS));

        // The task is over: its section goes away.
        std::fs::write(&path, "## Fait récemment\n- Jauge\n").unwrap();
        assert!(cache.check_all([folder], 7 + STATUS_MAX_AGE_MS));
        let status = cache
            .get(folder, 8 + STATUS_MAX_AGE_MS, STATUS_MAX_AGE_MS)
            .unwrap();
        assert!(status.tasks.is_empty());
        assert_eq!(status.done, strings(&["Jauge"]));
        assert!(status.updated_at.is_some_and(|at| at > 0));

        // The file is removed.
        std::fs::remove_file(&path).unwrap();
        assert!(cache.check(folder, 9 + STATUS_MAX_AGE_MS));
        assert_eq!(
            cache.get(folder, 10 + STATUS_MAX_AGE_MS, STATUS_MAX_AGE_MS),
            None
        );
    }

    #[test]
    fn the_watched_folders_are_listed_again_only_when_needed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("app");
        std::fs::create_dir(&folder).unwrap();
        let mut cache = StatusCache::default();
        // Never listed.
        assert!(cache.watch_list_due(0));
        cache.set_watched(vec![folder.clone()], 0);
        assert!(!cache.watch_list_due(WATCH_LIST_MS - 1));
        assert!(cache.watch_list_due(WATCH_LIST_MS));

        // The listed folders are the ones looked at.
        assert!(!cache.check_watched(1));
        std::fs::write(
            folder.join(STATUS_FILE),
            "## En cours : Jauge\n- [ ] Cœur\n",
        )
        .unwrap();
        assert!(cache.check_watched(2));
        assert!(!cache.check_watched(3));

        // A hook from a watched folder changes nothing; from elsewhere, the list is due.
        cache.note_hook(&folder.join("src"));
        assert!(!cache.watch_list_due(4));
        cache.note_hook(&dir.path().join("application"));
        assert!(cache.watch_list_due(4));
    }

    #[test]
    fn folders_most_recently_written_first() {
        let at = |updated_at: Option<i64>| ProjectStatus {
            next: vec!["X".into()],
            updated_at,
            ..ProjectStatus::default()
        };
        let folders = ["/w/api", "/w/web", "/w/docs", "/w/infra", "/w/old"];
        let statuses = folder_statuses(&folders, |folder| match folder.to_str() {
            Some("/w/api") => Some(at(Some(10))),
            Some("/w/web") => Some(at(Some(30))),
            // No STATUS.md here.
            Some("/w/docs") => None,
            Some("/w/infra") => Some(at(Some(10))),
            Some("/w/old") => Some(at(None)),
            _ => unreachable!(),
        });
        let order: Vec<&str> = statuses
            .iter()
            .map(|s| s.folder.to_str().unwrap())
            .collect();
        // The newest first; the same date in the folders' order; no date last.
        assert_eq!(order, ["/w/web", "/w/api", "/w/infra", "/w/old"]);
        assert!(folder_statuses(&folders, |_| None).is_empty());
    }

    #[test]
    fn the_session_shows_the_task_of_its_own_folder() {
        let folders = [
            Path::new("~/code/shop"),
            Path::new("~/code/shop/api"),
            Path::new("~/code/web"),
            Path::new("~/code/docs"),
        ];
        // Whole names, the deepest folder.
        assert_eq!(
            folder_holding(&folders, Path::new("~/code/shop/api/src")),
            Some(Path::new("~/code/shop/api"))
        );
        assert_eq!(
            folder_holding(&folders, Path::new("~/code/shop/front")),
            Some(Path::new("~/code/shop"))
        );
        assert_eq!(folder_holding(&folders, Path::new("~/code/website")), None);
        assert_eq!(
            folder_holding(&folders, Path::new("~/code/web")),
            Some(Path::new("~/code/web"))
        );

        // Tasks in « web » (the newest) and « shop/api ».
        let with_task = [Path::new("~/code/web"), Path::new("~/code/shop/api")];
        let chosen = |cwd: &str| task_folder_for(&folders, &with_task, Path::new(cwd));
        assert_eq!(
            chosen("~/code/shop/api/tests"),
            Some(Path::new("~/code/shop/api"))
        );
        assert_eq!(chosen("~/code/web"), Some(Path::new("~/code/web")));
        // Its folder has no task (or no STATUS.md): the newest task.
        assert_eq!(chosen("~/code/docs"), Some(Path::new("~/code/web")));
        assert_eq!(chosen("~/code/shop/front"), Some(Path::new("~/code/web")));
        // Outside the workspace.
        assert_eq!(chosen("~/elsewhere"), Some(Path::new("~/code/web")));
        assert_eq!(
            task_folder_for(&folders, &[], Path::new("~/code/web")),
            None
        );
    }

    #[test]
    fn a_session_shows_its_own_tasks() {
        let folders = [
            Path::new("/w/shop"),
            Path::new("/w/shop/api"),
            Path::new("/w/web"),
        ];
        let place = |folder: &'static str, owner: Option<&'static str>| TaskPlace {
            folder: Path::new(folder),
            owner,
        };
        let tasks = [
            place("/w/shop/api", Some("a")),
            place("/w/shop/api", Some("b")),
            place("/w/shop/api", Some("a")),
            place("/w/web", None),
        ];
        let shown =
            |session: &str, cwd: &str| tasks_for_session(&folders, &tasks, session, Path::new(cwd));
        // Its own sections, whatever its folder.
        assert_eq!(shown("a", "/w/web"), [0, 2]);
        assert_eq!(shown("b", "/w/shop/api/src"), [1]);
        // None of its own: the only section nobody writes, of its folder…
        assert_eq!(shown("c", "/w/web/src"), [3]);
        // …else the workspace's only one; never another session's.
        assert_eq!(shown("c", "/w/shop/api"), [3]);
        assert_eq!(shown("c", "/elsewhere"), [3]);

        // Two sections nobody writes in its folder: neither.
        let tasks = [place("/w/web", None), place("/w/web", None)];
        assert!(tasks_for_session(&folders, &tasks, "c", Path::new("/w/web")).is_empty());
        // One in its folder, one elsewhere: its folder's.
        let tasks = [place("/w/shop/api", None), place("/w/web", None)];
        assert_eq!(
            tasks_for_session(&folders, &tasks, "c", Path::new("/w/web")),
            [1]
        );
        // None in its folder, two elsewhere: neither.
        assert!(tasks_for_session(&folders, &tasks, "c", Path::new("/w/shop")).is_empty());
        assert!(tasks_for_session(&folders, &[], "c", Path::new("/w/web")).is_empty());
    }

    #[test]
    fn counts_and_other_tasks() {
        let status = ProjectStatus {
            to_validate: strings(&["A", "B"]),
            blockers: strings(&["C"]),
            ..ProjectStatus::default()
        };
        assert_eq!(status.counts_label(), "2 à valider · 1 bloquant");
        let status = ProjectStatus {
            blockers: strings(&["C", "D"]),
            ..ProjectStatus::default()
        };
        assert_eq!(status.counts_label(), "2 bloquants");
        assert_eq!(ProjectStatus::default().counts_label(), "");
        assert_eq!(other_tasks_label(0), None);
        assert_eq!(
            other_tasks_label(1).as_deref(),
            Some("+ 1 autre tâche en cours")
        );
        assert_eq!(
            other_tasks_label(3).as_deref(),
            Some("+ 3 autres tâches en cours")
        );
        assert_eq!(tasks_label(0), None);
        assert_eq!(tasks_label(1).as_deref(), Some("1 tâche en cours"));
        assert_eq!(tasks_label(4).as_deref(), Some("4 tâches en cours"));
        crate::i18n::with_language(crate::i18n::Language::En, || {
            let status = ProjectStatus {
                to_validate: strings(&["A", "B"]),
                blockers: strings(&["C"]),
                ..ProjectStatus::default()
            };
            assert_eq!(status.counts_label(), "2 to validate · 1 blocker");
            assert_eq!(
                other_tasks_label(1).as_deref(),
                Some("+ 1 other task in progress")
            );
            let task = TaskProgress {
                title: String::new(),
                steps: vec![TaskStep {
                    text: "A".into(),
                    done: false,
                }],
            };
            assert_eq!(task.steps_label(), "0 steps done out of 1");
            assert_eq!(tasks_label(1).as_deref(), Some("1 task in progress"));
            assert_eq!(tasks_label(4).as_deref(), Some("4 tasks in progress"));
        });
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize("À valider par Elouan :"), "a valider par elouan");
        assert_eq!(normalize("  ✅ Fait — récemment! "), "fait recemment");
        assert_eq!(section_of("1. Fait", true), Some(Section::Done));
        assert_eq!(section_of("Étape suivante", true), Some(Section::Next));
        assert_eq!(section_of("Bloquants (2)", true), Some(Section::Blockers));
        assert_eq!(section_of("Bloquants (2)", false), None);
        assert_eq!(
            section_of("À valider par Elouan", false),
            Some(Section::ToValidate)
        );
        assert_eq!(section_of("Contexte", true), None);
    }
}
