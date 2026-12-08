//! The workspace's files for `@` in the chat's composer: what git would see (`.gitignore`,
//! `.git/info/exclude` and the global ignore file respected, also outside a git repository),
//! hidden files included but not `.git` itself. Listed once, kept a little, then filtered on
//! each key with a fuzzy match, as Claude Code's own `@` menu does.

use super::links::ATTACHMENTS_FOLDER;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// At most this many files are listed per folder.
const MAX_FILES: usize = 50_000;
/// A listing is reused this long.
const FRESH_FOR: Duration = Duration::from_secs(30);
const CACHED_FOLDERS: usize = 8;

/// A file of the workspace, for the `@` menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceFile {
    /// Relative to the folder, `/` separators: what goes after `@`.
    pub path: String,
    /// `rules.ts`.
    pub name: String,
    /// `src/planning`; empty at the folder's root.
    pub dir: String,
}

#[derive(Debug, Clone)]
struct Entry {
    path: String,
    /// Lowercased, for matching.
    lower: String,
    /// Where the name starts in `path`.
    name_start: usize,
    modified_at: i64,
}

/// Listings of folders, kept for [`FRESH_FOR`].
#[derive(Default)]
pub struct FileIndex {
    folders: HashMap<PathBuf, (Instant, Arc<Vec<Entry>>)>,
}

impl FileIndex {
    /// The files of `folder` that match `query` (fuzzy: its characters in order, better on
    /// the name, at word starts, in a row), best first; the most recently changed files when
    /// the query is empty. Lists the folder when its listing is missing or old.
    pub fn search(&mut self, folder: &Path, query: &str, limit: usize) -> Vec<WorkspaceFile> {
        let entries = self.entries(folder);
        let query = query.trim().trim_start_matches('@').to_lowercase();
        let mut scored: Vec<(i64, &Entry)> = if query.is_empty() {
            entries.iter().map(|e| (e.modified_at, e)).collect()
        } else {
            entries
                .iter()
                .filter_map(|e| score(&query, e).map(|s| (s, e)))
                .collect()
        };
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
        scored
            .into_iter()
            .take(limit)
            .map(|(_, e)| WorkspaceFile {
                path: e.path.clone(),
                name: e.path[e.name_start..].to_string(),
                dir: e.path[..e.name_start].trim_end_matches('/').to_string(),
            })
            .collect()
    }

    fn entries(&mut self, folder: &Path) -> Arc<Vec<Entry>> {
        if let Some((at, entries)) = self.folders.get(folder) {
            if at.elapsed() < FRESH_FOR {
                return entries.clone();
            }
        }
        let entries = Arc::new(list(folder));
        if self.folders.len() >= CACHED_FOLDERS {
            if let Some(oldest) = self
                .folders
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(path, _)| path.clone())
            {
                self.folders.remove(&oldest);
            }
        }
        self.folders
            .insert(folder.to_path_buf(), (Instant::now(), entries.clone()));
        entries
    }
}

/// The folder's files, as git would see them.
fn list(folder: &Path) -> Vec<Entry> {
    let mut entries = Vec::new();
    let walker = ignore::WalkBuilder::new(folder)
        .hidden(false)
        .parents(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !(name == ".git" || name == ".DS_Store")
        })
        .build();
    for entry in walker.flatten() {
        if entries.len() >= MAX_FILES {
            break;
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Some(path) = super::relative_to(entry.path(), folder) else {
            continue;
        };
        // Mirador's own copies of joined files.
        if path.starts_with(ATTACHMENTS_FOLDER) {
            continue;
        }
        let modified_at = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .map_or(0, millis);
        let name_start = path.rfind('/').map_or(0, |i| i + 1);
        entries.push(Entry {
            lower: path.to_lowercase(),
            path,
            name_start,
            modified_at,
        });
    }
    entries
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// How well `query` (lowercase) matches the file; `None` when its characters are not all in
/// the path, in order. The name counts most: a query found whole in the name, then at its
/// start, beats one spread over the folders.
fn score(query: &str, entry: &Entry) -> Option<i64> {
    let path = entry.lower.as_str();
    let name = &path[entry.name_start..];
    let mut score: i64 = 0;
    if let Some(at) = name.find(query) {
        score += 1_000;
        if at == 0 {
            score += 500;
        }
        if name.len() == query.len() || name[query.len()..].starts_with('.') {
            score += 300;
        }
    } else if let Some(at) = path.find(query) {
        score += 400;
        if at == 0 || path[..at].ends_with('/') {
            score += 100;
        }
    } else {
        score += subsequence(query, path, entry.name_start)?;
    }
    // Shorter paths first among equals.
    score -= path.len() as i64;
    Some(score)
}

/// The query's characters in order in `path`: points for characters in a row, at the start
/// of a word, and in the name.
fn subsequence(query: &str, path: &str, name_start: usize) -> Option<i64> {
    let bytes = path.as_bytes();
    let mut score = 0;
    let mut position = 0;
    let mut previous: Option<usize> = None;
    for wanted in query.chars() {
        let found = path[position..].find(wanted)? + position;
        if previous.is_some_and(|p| p + 1 == found) {
            score += 15;
        }
        let at_word = found == 0 || matches!(bytes[found - 1], b'/' | b'-' | b'_' | b'.' | b' ');
        if at_word {
            score += 10;
        }
        if found >= name_start {
            score += 5;
        }
        previous = Some(found);
        position = found + wanted.len_utf8();
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn workspace() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for path in [
            "src/planning/rules.ts",
            "src/slots.ts",
            "src/slots.test.ts",
            "apps/api/prisma/schema.prisma",
            "docs/regles-livraison.md",
            "node_modules/left-pad/index.js",
            "dist/bundle.js",
            ".github/workflows/ci.yml",
            ".mirador/attachments/20261207-120000-capture.png",
            "notes.local.md",
        ] {
            let full = root.join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, "x").unwrap();
        }
        fs::write(root.join(".gitignore"), "node_modules/\ndist\n*.local.md\n").unwrap();
        dir
    }

    #[test]
    fn lists_what_git_would_see() {
        let dir = workspace();
        let mut index = FileIndex::default();
        let mut all: Vec<String> = index
            .search(dir.path(), "", 100)
            .into_iter()
            .map(|f| f.path)
            .collect();
        all.sort();
        assert_eq!(
            all,
            vec![
                ".github/workflows/ci.yml",
                ".gitignore",
                "apps/api/prisma/schema.prisma",
                "docs/regles-livraison.md",
                "src/planning/rules.ts",
                "src/slots.test.ts",
                "src/slots.ts",
            ]
        );
    }

    #[test]
    fn filters_fuzzily_the_name_first() {
        let dir = workspace();
        let mut index = FileIndex::default();
        let paths = |query: &str, index: &mut FileIndex| -> Vec<String> {
            index
                .search(dir.path(), query, 3)
                .into_iter()
                .map(|f| f.path)
                .collect()
        };
        assert_eq!(paths("slots", &mut index)[0], "src/slots.ts");
        assert_eq!(paths("rules", &mut index), vec!["src/planning/rules.ts"]);
        // Spread over the path: `s`rc/`pl`anning/`ru`les.
        assert_eq!(paths("splru", &mut index), vec!["src/planning/rules.ts"]);
        assert_eq!(
            paths("@schema", &mut index),
            vec!["apps/api/prisma/schema.prisma"]
        );
        assert!(paths("zzz", &mut index).is_empty());
        let rules = index.search(dir.path(), "rules", 1).remove(0);
        assert_eq!(
            (rules.name.as_str(), rules.dir.as_str()),
            ("rules.ts", "src/planning")
        );
    }
}
