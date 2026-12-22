//! The editor windows where Claude Code's extension runs. Each one writes
//! `~/.claude/ide/<port>.lock`, which names its folders, for the `claude` of a terminal to find
//! it.
//!
//! Used to know that the window opened on a new isolated copy is there, where the system tells
//! nothing about the windows (Windows, Linux): a request handed over too early would go to
//! another project's window. The file also holds the window's secret: only its folders are read.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PAUSE: Duration = Duration::from_millis(250);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lock {
    #[serde(default)]
    workspace_folders: Vec<PathBuf>,
}

/// Waits until a window shows `folder`; false when none does after `limit`.
pub fn wait_for(claude_home: &Path, folder: &Path, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if is_open(claude_home, folder) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(PAUSE);
    }
}

fn is_open(claude_home: &Path, folder: &Path) -> bool {
    let Ok(files) = std::fs::read_dir(claude_home.join("ide")) else {
        return false;
    };
    // The editor writes `c:\…` on Windows, and a link's own path anywhere.
    let real = |path: &Path| crate::paths::canonical(path).unwrap_or_else(|_| path.to_path_buf());
    let wanted = real(folder);
    files
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|e| e == "lock"))
        .filter_map(|path| std::fs::read(path).ok())
        .filter_map(|text| serde_json::from_slice::<Lock>(&text).ok())
        .any(|lock| lock.workspace_folders.iter().any(|f| real(f) == wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_the_window_of_a_folder_and_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let (copy, other) = (dir.path().join("copy"), dir.path().join("other"));
        for folder in [&copy, &other, &dir.path().join("ide")] {
            std::fs::create_dir(folder).unwrap();
        }
        let short = Duration::from_millis(1);
        assert!(!wait_for(dir.path(), &copy, short), "no window yet");

        let write = |port: u32, folder: &Path| {
            let text = serde_json::json!({
                "pid": 1, "workspaceFolders": [folder], "ideName": "Cursor", "authToken": "x",
            });
            std::fs::write(
                dir.path().join(format!("ide/{port}.lock")),
                text.to_string(),
            )
            .unwrap();
        };
        write(1, &other);
        std::fs::write(dir.path().join("ide/2.lock"), "not a lock").unwrap();
        assert!(!wait_for(dir.path(), &copy, short), "another project's");
        write(3, &copy);
        assert!(wait_for(dir.path(), &copy, short));
    }

    #[test]
    fn waits_for_a_window_that_opens_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let (home, copy) = (dir.path().to_path_buf(), dir.path().join("copy"));
        std::fs::create_dir(&copy).unwrap();
        let opened = copy.clone();
        let editor = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            std::fs::create_dir(home.join("ide")).unwrap();
            let text = serde_json::json!({ "workspaceFolders": [opened] }).to_string();
            std::fs::write(home.join("ide/4.lock"), text).unwrap();
        });
        assert!(wait_for(dir.path(), &copy, Duration::from_secs(10)));
        editor.join().unwrap();
    }
}
