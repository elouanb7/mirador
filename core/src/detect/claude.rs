//! Folders where Claude Code already ran: the `projects` key of `~/.claude.json`, and the
//! transcripts in `~/.claude/projects/`.
//!
//! The transcript folder names replace every non-alphanumeric character with `-` and cannot be
//! turned back into paths: the real path is the `cwd` field inside the transcript.

use super::{Sighting, SightingKind};
use crate::util::mtime_ms;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Lines read at most at the start of a transcript to find its `cwd`.
const CWD_SCAN_LINES: usize = 64;

pub fn sightings(claude_home: &Path, claude_json: &Path) -> Vec<Sighting> {
    let mut out: Vec<Sighting> = config_projects(claude_json)
        .into_iter()
        .map(|path| sighting(path, None))
        .collect();
    out.extend(transcript_folders(&claude_home.join("projects")));
    out
}

fn sighting(path: PathBuf, seen_at: Option<i64>) -> Sighting {
    Sighting {
        path,
        kind: SightingKind::Folder,
        source: "claude".to_string(),
        seen_at,
        editor_rank: None,
    }
}

fn config_projects(claude_json: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(claude_json) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    json.get("projects")
        .and_then(Value::as_object)
        .map(|projects| projects.keys().map(PathBuf::from).collect())
        .unwrap_or_default()
}

/// For each transcript folder, the `cwd` of its newest transcript and that file's date.
fn transcript_folders(projects: &Path) -> Vec<Sighting> {
    let Ok(entries) = std::fs::read_dir(projects) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let newest = std::fs::read_dir(entry.path())
                .ok()?
                .flatten()
                .map(|f| f.path())
                .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
                .filter_map(|p| mtime_ms(&p).map(|t| (t, p)))
                .max()?;
            Some(sighting(transcript_cwd(&newest.1)?, Some(newest.0)))
        })
        .collect()
}

pub fn transcript_cwd(transcript: &Path) -> Option<PathBuf> {
    let file = std::fs::File::open(transcript).ok()?;
    BufReader::new(file)
        .lines()
        .take(CWD_SCAN_LINES)
        .map_while(Result::ok)
        .find_map(|line| {
            let entry: Value = serde_json::from_str(&line).ok()?;
            entry.get("cwd")?.as_str().map(PathBuf::from)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reads_config_and_newest_transcript() {
        let dir = tempfile::tempdir().unwrap();
        let claude_json = dir.path().join(".claude.json");
        fs::write(
            &claude_json,
            r#"{"projects": {"/w/a": {}, "/w/b": {"lastSessionId": "x"}}}"#,
        )
        .unwrap();
        let folder = dir.path().join(".claude/projects/-w-c");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("1.jsonl"),
            "{\"type\":\"summary\"}\n{\"cwd\":\"/w/c\",\"sessionId\":\"1\"}\n",
        )
        .unwrap();

        let found = sightings(&dir.path().join(".claude"), &claude_json);
        let paths: Vec<_> = found
            .iter()
            .map(|s| s.path.to_string_lossy().into_owned())
            .collect();
        assert_eq!(paths, vec!["/w/a", "/w/b", "/w/c"]);
        assert!(found[2].seen_at.is_some());
    }
}
