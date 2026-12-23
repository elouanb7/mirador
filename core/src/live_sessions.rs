//! Claude Code's own list of the processes running now: one `~/.claude/sessions/<pid>.json`
//! per process (the terminal's, each editor tab's), with the session it holds, its folder, what
//! started it (`entrypoint`: `claude-vscode` for Cursor and VS Code, `cli` for a terminal) and
//! where it stands (`status`: `idle`, `busy`, `waiting`…). The Claude Code extension reads the
//! same files to tell a conversation « still open somewhere else ».
//!
//! Only the `<pid>.json` files are read: the other files of that folder (`<pid>.<hash>.key`)
//! are Claude Code's secrets and stay closed.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The `entrypoint` of a session the Claude Code extension runs (Cursor, VS Code).
pub const EDITOR_ENTRYPOINT: &str = "claude-vscode";

/// One running Claude Code process, as it describes itself.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSession {
    pub pid: u32,
    pub session_id: String,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    /// `interactive` for a conversation someone types into; `bg`, `daemon-worker` for the
    /// background ones.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub entrypoint: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    /// When the process started, in milliseconds.
    #[serde(default)]
    pub started_at: Option<i64>,
}

impl LiveSession {
    /// Claude neither works nor waits for an answer in it.
    pub fn is_idle(&self) -> bool {
        self.status.as_deref() == Some("idle")
    }

    /// A tab of the Claude Code extension (Cursor, VS Code).
    pub fn in_editor(&self) -> bool {
        self.entrypoint.as_deref() == Some(EDITOR_ENTRYPOINT)
    }

    pub fn is_interactive(&self) -> bool {
        self.kind.as_deref() == Some("interactive")
    }
}

/// `~/.claude/sessions` (or under `$CLAUDE_CONFIG_DIR`).
pub fn sessions_dir() -> PathBuf {
    crate::paths::claude_home().join("sessions")
}

/// Every process listed in `dir`, the dead ones included (a process killed hard leaves its
/// file). Unreadable files are skipped.
pub fn read_dir(dir: &Path) -> Vec<LiveSession> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| is_process_file(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| std::fs::read(entry.path()).ok())
        .filter_map(|bytes| serde_json::from_slice::<LiveSession>(&bytes).ok())
        .collect()
}

/// `12688.json`: a process's own file. Never `12688.<hash>.key`.
fn is_process_file(name: &str) -> bool {
    name.strip_suffix(".json")
        .is_some_and(|stem| !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit()))
}

/// The live processes that hold `session_id`, but those of `own_pids` (Mirador's own).
pub fn holders(
    listed: &[LiveSession],
    session_id: &str,
    own_pids: &[u32],
    alive: impl Fn(u32) -> bool,
) -> Vec<LiveSession> {
    listed
        .iter()
        .filter(|s| s.session_id.eq_ignore_ascii_case(session_id))
        .filter(|s| !own_pids.contains(&s.pid))
        .filter(|s| alive(s.pid))
        .cloned()
        .collect()
}

/// When the live process that holds `session_id` started, in milliseconds (the oldest of them, 0
/// when it does not tell); `None` when none holds it.
pub fn held_since(
    listed: &[LiveSession],
    session_id: &str,
    alive: impl Fn(u32) -> bool,
) -> Option<i64> {
    holders(listed, session_id, &[], alive)
        .iter()
        .map(|holder| holder.started_at.unwrap_or(0))
        .min()
}

/// Whether `pid` is one of `roots`, or was started by one of them (a wrapper between
/// Mirador's terminal and Claude Code). Asks `ps` for the parents: call it only for the few
/// processes found holding a session.
pub fn descends_from(pid: u32, roots: &[u32]) -> bool {
    let mut current = pid;
    for _ in 0..8 {
        if roots.contains(&current) {
            return true;
        }
        match parent_pid(current) {
            Some(parent) if parent > 1 && parent != current => current = parent,
            _ => return false,
        }
    }
    false
}

#[cfg(unix)]
fn parent_pid(pid: u32) -> Option<u32> {
    let output = std::process::Command::new("ps")
        .args(["-o", "ppid=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

#[cfg(windows)]
fn parent_pid(pid: u32) -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    // SAFETY: the entry says its own size, as asked; the handle is closed once.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 && found.is_none() {
            if entry.th32ProcessID == pid {
                found = Some(entry.th32ParentProcessID);
            }
            more = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
        found
    }
}

/// Whether the process `pid` still runs. When it cannot be told, it is taken as running: a
/// conversation is never thought free when it may not be.
pub fn is_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return false;
        };
        if pid <= 0 {
            return false;
        }
        // SAFETY: kill(2) with signal 0 only checks that the process exists.
        let found = unsafe { libc::kill(pid, 0) } == 0;
        found || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, STILL_ACTIVE,
        };
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: plain calls; the handle is closed once, and only when it was given.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                // No process has this number; any other error is a refusal: it is there.
                return GetLastError() != ERROR_INVALID_PARAMETER;
            }
            let mut code = 0;
            let read = GetExitCodeProcess(process, &mut code);
            CloseHandle(process);
            read == 0 || code == STILL_ACTIVE as u32
        }
    }
}

/// Asks the process `pid` to leave as when its window closes (`SIGTERM`: Claude Code saves its
/// conversation and runs its `SessionEnd` hooks), then waits up to `grace` for it to be gone.
/// Never the hard way: the process is not Mirador's. True once it is gone.
pub fn ask_to_leave(pid: u32, grace: Duration) -> bool {
    #[cfg(unix)]
    {
        let Ok(raw) = libc::pid_t::try_from(pid) else {
            return false;
        };
        if raw <= 0 {
            return false;
        }
        // SAFETY: kill(2) only sends a signal; a stale pid fails with ESRCH.
        unsafe {
            libc::kill(raw, libc::SIGTERM);
        }
        let deadline = Instant::now() + grace;
        while is_alive(pid) {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        true
    }
    #[cfg(not(unix))]
    {
        let _ = (pid, grace, Instant::now());
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, body: &str) {
        std::fs::write(dir.join(name), body).unwrap();
    }

    #[test]
    fn reads_the_processes_and_never_the_keys() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "12688.json",
            r#"{"pid":12688,"sessionId":"587AE284-0000","cwd":"/work/app","kind":"interactive","entrypoint":"claude-vscode","status":"idle","messagingSocketPath":"/tmp/x.sock"}"#,
        );
        write(
            dir.path(),
            "40000.json",
            r#"{"pid":40000,"sessionId":"other","kind":"interactive","entrypoint":"cli","status":"busy"}"#,
        );
        // A key file that would parse: never read.
        write(
            dir.path(),
            "12688.1b92a7ae.key",
            r#"{"pid":1,"sessionId":"587ae284-0000"}"#,
        );
        write(dir.path(), "broken.json", "{");
        write(dir.path(), "50000.json", "not json");
        let mut listed = read_dir(dir.path());
        listed.sort_by_key(|s| s.pid);
        assert_eq!(listed.len(), 2);
        assert!(listed[0].in_editor() && listed[0].is_idle() && listed[0].is_interactive());
        assert_eq!(listed[0].cwd.as_deref(), Some(Path::new("/work/app")));
        assert!(!listed[1].in_editor() && !listed[1].is_idle());
        assert!(read_dir(&dir.path().join("missing")).is_empty());
    }

    #[test]
    fn holders_are_the_live_others() {
        let session = |pid: u32, id: &str| LiveSession {
            pid,
            session_id: id.into(),
            cwd: None,
            kind: Some("interactive".into()),
            entrypoint: Some(EDITOR_ENTRYPOINT.into()),
            status: Some("idle".into()),
            started_at: (pid != 3).then_some(1_000 + i64::from(pid)),
        };
        let listed = [
            session(1, "abc"),
            session(2, "ABC"),
            session(3, "abc"),
            session(4, "xyz"),
        ];
        let held = holders(&listed, "abc", &[3], |pid| pid != 2);
        assert_eq!(held.iter().map(|s| s.pid).collect::<Vec<_>>(), [1]);
        assert!(holders(&listed, "none", &[], |_| true).is_empty());
        assert_eq!(held_since(&listed, "abc", |pid| pid != 3), Some(1_001));
        assert_eq!(held_since(&listed, "abc", |_| true), Some(0));
        assert_eq!(held_since(&listed, "abc", |pid| pid == 4), None);
    }

    #[test]
    fn tells_a_live_process_and_what_started_it() {
        let me = std::process::id();
        assert!(is_alive(me));
        assert!(!is_alive(u32::MAX - 1));
        assert!(descends_from(me, &[me]));
        let parent = parent_pid(me).unwrap();
        assert!(descends_from(me, &[parent]));
        assert!(!descends_from(parent, &[me]));
    }

    #[cfg(unix)]
    #[test]
    fn asks_a_process_to_leave() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        assert!(is_alive(pid));
        // The waiting is done by a reaper here (`sleep` is this test's child).
        let reaper = std::thread::spawn(move || child.wait());
        assert!(ask_to_leave(pid, Duration::from_secs(4)));
        reaper.join().unwrap().unwrap();
        assert!(!is_alive(pid));
    }
}
