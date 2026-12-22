//! Which session writes which « En cours » section of a `STATUS.md`.
//!
//! Several sessions may work in the same repository, each with its own « ## En cours : <tâche> »
//! section in the same file. Claude Code keeps no task list Mirador could read, so the sections
//! are told apart by the hooks: when a session's `Edit`, `MultiEdit` or `Write` lands on the
//! `STATUS.md` at the root of a workspace's folder (`PostToolUse`), the sections it touched
//! become that session's. Kept in the base by file and section title (`task_owners`).
//!
//! Touched, in order of trust:
//! - the file before the write is known (Claude Code's `tool_response.originalFile`, or the
//!   edit undone on the file as read just after): the sections that are new or changed;
//! - otherwise, the sections whose heading is in the written text (`new_string`, `content`),
//!   those that changed from `old_string` (a heading kept as an anchor is not touched), never
//!   another session's on a whole `Write`;
//! - otherwise, the section of the file as read just after that holds the written text.
//!
//! A section that is no longer in the file forgets its session. A section nobody is known to
//! write (written by `sed`, by hand, or before Mirador) has no owner: the apps show it without
//! a session's name.

use crate::hook_event::{HookEvent, POST_TOOL_USE};
use crate::model::{Snapshot, Workspace};
use crate::project_status::{self, STATUS_FILE, TaskProgress};
use crate::store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The session that last wrote an « En cours » section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskOwner {
    /// `<folder>/STATUS.md`, the folder as its workspace lists it.
    pub file: PathBuf,
    /// The section's task, as the parser reads it (`TaskProgress::title`).
    pub title: String,
    pub session_id: String,
    /// When the session last wrote the section (milliseconds).
    pub updated_at: i64,
}

/// Claude Code's tools that write a file.
const EDIT: &str = "Edit";
const MULTI_EDIT: &str = "MultiEdit";
const WRITE: &str = "Write";

/// What a tool wrote to a `STATUS.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusWrite {
    /// The file as the tool named it (absolute).
    pub file: PathBuf,
    pub change: Change,
    /// The file just before, when Claude Code tells it (empty for a file it created).
    pub before: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// `Edit` (one) or `MultiEdit`, in their order.
    Edits(Vec<Edit>),
    /// `Write`: the whole file.
    Whole(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub old: String,
    pub new: String,
    pub replace_all: bool,
}

/// The write a `PostToolUse` tells of, when it is an `Edit`, `MultiEdit` or `Write` of a file
/// named `STATUS.md`.
pub fn status_write(event: &HookEvent) -> Option<StatusWrite> {
    if event.name != POST_TOOL_USE {
        return None;
    }
    let tool = event.tool_name()?;
    let input = event.raw.get("tool_input")?;
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(String::from);
    let path = PathBuf::from(text(input, "file_path")?);
    let named = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(STATUS_FILE));
    if !named {
        return None;
    }
    let edit = |value: &Value| {
        Some(Edit {
            old: text(value, "old_string")?,
            new: text(value, "new_string")?,
            replace_all: value
                .get("replace_all")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    };
    let change = match tool {
        EDIT => Change::Edits(vec![edit(input)?]),
        MULTI_EDIT => Change::Edits(
            input
                .get("edits")?
                .as_array()?
                .iter()
                .map(edit)
                .collect::<Option<Vec<_>>>()?,
        ),
        WRITE => Change::Whole(text(input, "content")?),
        _ => return None,
    };
    let response = event.raw.get("tool_response");
    let before = response.and_then(|r| match r.get("originalFile") {
        Some(Value::String(text)) => Some(text.clone()),
        // A file the tool created had nothing before.
        _ if r.get("type").and_then(Value::as_str) == Some("create") => Some(String::new()),
        _ => None,
    });
    let file = if path.is_absolute() {
        path
    } else {
        event.cwd.join(path)
    };
    Some(StatusWrite {
        file,
        change,
        before,
    })
}

/// The workspace folder whose `STATUS.md` `file` is (the file sits at its root), as the
/// workspace lists it.
pub fn status_folder<'a>(workspaces: &'a [Workspace], file: &Path) -> Option<&'a Path> {
    let parent = file.parent()?;
    let folders = || workspaces.iter().flat_map(|w| w.folders.iter());
    if let Some(folder) = folders().find(|folder| folder.as_path() == parent) {
        return Some(folder);
    }
    // The same folder written another way (a link, `/private/tmp` for `/tmp`).
    let real = crate::paths::canonical(parent).ok()?;
    folders()
        .find(|folder| crate::paths::canonical(folder).is_ok_and(|f| f == real))
        .map(PathBuf::as_path)
}

/// The titles of the sections `session_id` touched with `write`. `after` is the file as read
/// just after the write, when it could be; `owners` are the sections of that file known to be
/// written by a session.
pub fn touched_titles(
    write: &StatusWrite,
    after: Option<&str>,
    owners: &[TaskOwner],
    session_id: &str,
) -> Vec<String> {
    if let Some((before, after)) = before_and_after(write, after) {
        let before = project_status::parse_project_status(&before).tasks;
        let titles = project_status::parse_project_status(&after)
            .tasks
            .into_iter()
            .filter(|task| !before.contains(task))
            .map(|task| task.title);
        return unique(titles);
    }
    let owner = |title: &str| {
        owners
            .iter()
            .find(|o| o.title == title)
            .map(|o| o.session_id.as_str())
    };
    match &write.change {
        // A whole file without what it replaced: every section is in it, so only those nobody
        // else writes.
        Change::Whole(content) => unique(
            project_status::parse_project_status(content)
                .tasks
                .into_iter()
                .map(|task| task.title)
                .filter(|title| owner(title).is_none_or(|o| o == session_id)),
        ),
        Change::Edits(edits) => {
            let mut titles = Vec::new();
            for edit in edits {
                let new = project_status::parse_project_status(&edit.new).tasks;
                if new.is_empty() {
                    titles.extend(holding_section(after, &edit.new, &owner, session_id));
                    continue;
                }
                // A heading in the text: its section, unless the edit left it as it was.
                let old = project_status::parse_project_status(&edit.old).tasks;
                titles.extend(
                    new.into_iter()
                        .filter(|task| !old.contains(task))
                        .map(|task| task.title),
                );
            }
            unique(titles.into_iter())
        }
    }
}

/// The file before and after the write: from Claude Code's copy of the file before, else by
/// undoing the edits on the file read after (each new text found once, and not « replace all »).
fn before_and_after(write: &StatusWrite, after: Option<&str>) -> Option<(String, String)> {
    if let Some(before) = &write.before {
        if let Some(applied) = apply(before, &write.change) {
            return Some((before.clone(), applied));
        }
    }
    let after = after?;
    let Change::Edits(edits) = &write.change else {
        return None;
    };
    let mut text = after.to_string();
    for edit in edits.iter().rev() {
        if edit.replace_all || edit.new.is_empty() || text.matches(&edit.new).count() != 1 {
            return None;
        }
        text = text.replacen(&edit.new, &edit.old, 1);
    }
    Some((text, after.to_string()))
}

/// `change` made on `before`; `None` when an edit does not find its text.
fn apply(before: &str, change: &Change) -> Option<String> {
    match change {
        Change::Whole(content) => Some(content.clone()),
        Change::Edits(edits) => {
            let mut text = before.to_string();
            for edit in edits {
                if edit.old.is_empty() || !text.contains(&edit.old) {
                    return None;
                }
                text = if edit.replace_all {
                    text.replace(&edit.old, &edit.new)
                } else {
                    text.replacen(&edit.old, &edit.new, 1)
                };
            }
            Some(text)
        }
    }
}

/// The section of `after` that holds `written` (a step ticked, a line added): the session's
/// own when it is one of several, else the only one, else the only one nobody writes.
fn holding_section<'a>(
    after: Option<&str>,
    written: &str,
    owner: &impl Fn(&str) -> Option<&'a str>,
    session_id: &str,
) -> Vec<String> {
    let Some(after) = after.filter(|_| !written.trim().is_empty()) else {
        return Vec::new();
    };
    let sections = project_status::task_sections(after);
    let mut found: Vec<String> = Vec::new();
    for (start, _) in after.match_indices(written) {
        let end = start + written.len();
        for (task, span) in &sections {
            if span.start < end && start < span.end && !found.contains(&task.title) {
                found.push(task.title.clone());
            }
        }
    }
    if found.iter().any(|t| owner(t) == Some(session_id)) {
        found.retain(|t| owner(t) == Some(session_id));
        return found;
    }
    if found.len() > 1 {
        found.retain(|t| owner(t).is_none());
    }
    if found.len() == 1 { found } else { Vec::new() }
}

fn unique(titles: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for title in titles {
        if !out.contains(&title) {
            out.push(title);
        }
    }
    out
}

/// After a `PostToolUse`: the sections of a workspace's `STATUS.md` the session touched become
/// its own, and the sections gone from the file forget their session. True when something
/// changed. A file that cannot be read changes nothing.
pub fn record(
    store: &Store,
    workspaces: &[Workspace],
    event: &HookEvent,
    now: i64,
) -> Result<bool, StoreError> {
    let Some(write) = status_write(event) else {
        return Ok(false);
    };
    let Some(folder) = status_folder(workspaces, &write.file) else {
        return Ok(false);
    };
    let file = folder.join(STATUS_FILE);
    let after = std::fs::read_to_string(&write.file).ok();
    let owners: Vec<TaskOwner> = store
        .task_owners()?
        .into_iter()
        .filter(|o| o.file == file)
        .collect();
    let mut changed = false;
    for title in touched_titles(&write, after.as_deref(), &owners, &event.session_id) {
        changed |= store.set_task_owner(&file, &title, &event.session_id, now)?;
    }
    if let Some(after) = &after {
        changed |= forget_missing(
            store,
            &file,
            &project_status::parse_project_status(after).tasks,
        )?;
    }
    Ok(changed)
}

/// The sections of `file` that are not among `tasks` forget their session. True when one did.
pub fn forget_missing(
    store: &Store,
    file: &Path,
    tasks: &[TaskProgress],
) -> Result<bool, StoreError> {
    let titles: Vec<&str> = tasks.iter().map(|t| t.title.as_str()).collect();
    Ok(store.forget_task_owners(file, &titles)? > 0)
}

/// Fills `snapshot.task_owners`.
pub fn apply_to(store: &Store, snapshot: &mut Snapshot) -> Result<(), StoreError> {
    snapshot.task_owners = store.task_owners()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn edit(old: &str, new: &str) -> Change {
        Change::Edits(vec![Edit {
            old: old.into(),
            new: new.into(),
            replace_all: false,
        }])
    }

    fn write(change: Change, before: Option<&str>) -> StatusWrite {
        StatusWrite {
            file: PathBuf::from("/w/app/STATUS.md"),
            change,
            before: before.map(String::from),
        }
    }

    fn owner(title: &str, session_id: &str) -> TaskOwner {
        TaskOwner {
            file: PathBuf::from("/w/app/STATUS.md"),
            title: title.into(),
            session_id: session_id.into(),
            updated_at: 1,
        }
    }

    const A: &str = "## En cours : Tâche A\n- [x] a1\n- [ ] a2\n";
    const B: &str = "## En cours : Tâche B\n- [ ] b1\n- [ ] b2\n";
    const REST: &str = "## Fait récemment\n- Rien de neuf.\n";

    #[test]
    fn reads_the_write_from_the_hook() {
        let event = HookEvent::parse(json!({
            "session_id": "s1", "cwd": "/w/app", "hook_event_name": "PostToolUse",
            "tool_name": "MultiEdit",
            "tool_input": {"file_path": "STATUS.md", "edits": [
                {"old_string": "- [ ] a2", "new_string": "- [x] a2"},
                {"old_string": "x", "new_string": "y", "replace_all": true}
            ]},
            "tool_response": {"filePath": "/w/app/STATUS.md", "originalFile": A}
        }))
        .unwrap();
        let write = status_write(&event).unwrap();
        assert_eq!(write.file, PathBuf::from("/w/app/STATUS.md"));
        assert_eq!(write.before.as_deref(), Some(A));
        let Change::Edits(edits) = &write.change else {
            panic!("edits")
        };
        assert_eq!(edits.len(), 2);
        assert!(edits[1].replace_all);

        // A new file: nothing before.
        let created = HookEvent::parse(json!({
            "session_id": "s1", "cwd": "/w/app", "hook_event_name": "PostToolUse",
            "tool_name": "Write", "tool_input": {"file_path": "/w/app/STATUS.md", "content": A},
            "tool_response": {"type": "create", "filePath": "/w/app/STATUS.md", "originalFile": null}
        }))
        .unwrap();
        assert_eq!(status_write(&created).unwrap().before.as_deref(), Some(""));

        // Another file, another tool, another event: nothing.
        for (name, tool, path) in [
            ("PostToolUse", "Edit", "/w/app/README.md"),
            ("PostToolUse", "Read", "/w/app/STATUS.md"),
            ("PreToolUse", "Edit", "/w/app/STATUS.md"),
        ] {
            let event = HookEvent::parse(json!({
                "session_id": "s1", "cwd": "/w/app", "hook_event_name": name, "tool_name": tool,
                "tool_input": {"file_path": path, "old_string": "a", "new_string": "b"}
            }))
            .unwrap();
            assert_eq!(status_write(&event), None, "{name} {tool} {path}");
        }
    }

    #[test]
    fn with_the_file_before_only_what_changed() {
        // B's section added under A's: only B's.
        let before = format!("{A}{REST}");
        let after = format!("{A}{B}{REST}");
        let added = write(edit(REST, &format!("{B}{REST}")), Some(&before));
        assert_eq!(touched_titles(&added, Some(&after), &[], "b"), ["Tâche B"]);
        // The same written whole: still only B's.
        let whole = write(Change::Whole(after.clone()), Some(&before));
        assert_eq!(touched_titles(&whole, None, &[], "b"), ["Tâche B"]);
        // A box ticked in A's: A's.
        let ticked = write(edit("- [ ] a2", "- [x] a2"), Some(&after));
        assert_eq!(
            touched_titles(&ticked, None, &[owner("Tâche A", "a")], "a"),
            ["Tâche A"]
        );
        // A section removed, another line changed: nothing touched.
        let removed = write(edit(B, ""), Some(&after));
        assert!(touched_titles(&removed, None, &[], "b").is_empty());
    }

    #[test]
    fn without_the_file_before_the_edit_is_undone_on_the_file_after() {
        let after = format!("{A}## En cours : Tâche B\n- [x] b1\n- [ ] b2\n{REST}");
        let ticked = write(edit("- [ ] b1", "- [x] b1"), None);
        assert_eq!(touched_titles(&ticked, Some(&after), &[], "b"), ["Tâche B"]);
        // Its heading kept as an anchor: the section changed all the same.
        let anchored = write(
            edit(
                "## En cours : Tâche B\n- [ ] b1",
                "## En cours : Tâche B\n- [x] b1",
            ),
            None,
        );
        assert_eq!(
            touched_titles(&anchored, Some(&after), &[], "b"),
            ["Tâche B"]
        );
    }

    #[test]
    fn without_any_file_the_written_text_decides() {
        // Nothing read after: the headings in the text decide.
        let edit_b = write(
            edit("## Fait récemment", &format!("{B}## Fait récemment")),
            None,
        );
        assert_eq!(touched_titles(&edit_b, None, &[], "b"), ["Tâche B"]);
        // A heading kept as an anchor, the line before it changed: not that section.
        let anchor = write(
            edit(
                "- [ ] a2\n## En cours : Tâche B",
                "- [x] a2\n## En cours : Tâche B",
            ),
            None,
        );
        assert!(touched_titles(&anchor, None, &[], "a").is_empty());
        // No heading: the section of the file after that holds the text.
        let after = format!("{A}{B}{REST}");
        let line = write(
            Change::Edits(vec![Edit {
                old: "- [ ] b2".into(),
                new: "- [ ] b2".into(),
                replace_all: true,
            }]),
            None,
        );
        assert_eq!(touched_titles(&line, Some(&after), &[], "b"), ["Tâche B"]);
        // Found in two sections: the session's own one, else the only one nobody writes.
        let twice = format!("{A}- [ ] commun\n{B}- [ ] commun\n");
        let common = write(
            Change::Edits(vec![Edit {
                old: "- [x] commun".into(),
                new: "- [ ] commun".into(),
                replace_all: true,
            }]),
            None,
        );
        assert_eq!(
            touched_titles(&common, Some(&twice), &[owner("Tâche B", "b")], "b"),
            ["Tâche B"]
        );
        assert_eq!(
            touched_titles(&common, Some(&twice), &[owner("Tâche B", "b")], "c"),
            ["Tâche A"]
        );
        assert!(touched_titles(&common, Some(&twice), &[], "c").is_empty());
    }

    #[test]
    fn a_whole_write_without_the_file_before_takes_no_other_sessions_section() {
        let whole = write(Change::Whole(format!("{A}{B}{REST}")), None);
        assert_eq!(
            touched_titles(&whole, None, &[owner("Tâche A", "a")], "b"),
            ["Tâche B"]
        );
        assert_eq!(
            touched_titles(&whole, None, &[owner("Tâche A", "a")], "a"),
            ["Tâche A", "Tâche B"]
        );
    }
}
