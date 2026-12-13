//! A permission answered in the editor while the hook waits.
//!
//! Claude Code does not stop the hook then: it lets it run until the tool ends (minutes for a
//! long command), and Mirador would show the request all along. For a Bash call, the approved
//! command starts at once in a shell that Claude Code spawns itself
//! (`/bin/zsh -c source … && eval '<command>' < /dev/null && pwd -P >| …`). Seeing that shell
//! among Claude Code's children, started since the hook waits, tells the request is settled.
//! Read with `ps`; Unix only.

use serde_json::Value;
use std::process::Command;
use std::time::Duration;

/// How often Claude Code's children are listed while the hook waits.
pub const POLL: Duration = Duration::from_millis(700);
/// Seconds a shell may have run before the hook saw it and still count: `ps` counts whole
/// seconds, and the approved command starts between two looks.
const START_SLACK_SECS: u64 = 2;

/// The command of a Bash permission request; `None` for any other request.
pub fn bash_command(event: &Value) -> Option<String> {
    if event.get("hook_event_name").and_then(Value::as_str) != Some("PermissionRequest")
        || event.get("tool_name").and_then(Value::as_str) != Some("Bash")
    {
        return None;
    }
    let command = event.get("tool_input")?.get("command")?.as_str()?.trim();
    (!command.is_empty()).then(|| command.to_string())
}

/// The whole command as `ps` prints it, blanks at both ends left out: control characters as
/// `\ooo` (`\012` for a new line); anything else as is. The whole of it, not its first
/// characters: two subagents often run commands that start the same (`cd <folder> && …`), and
/// the other's would pass for this one.
pub fn needle(command: &str) -> String {
    let mut printed = String::with_capacity(command.len());
    for c in command.trim().chars() {
        let code = u32::from(c);
        if code < 0x20 || code == 0x7f {
            printed.push_str(&format!("\\{code:03o}"));
        } else {
            printed.push(c);
        }
    }
    printed
}

/// Whether `ps` lines (`<ppid> <elapsed> <command…>`) show a child of `claude`, started at most
/// `max_age_secs` ago, that evaluates exactly the command (`needle`). A shell already running
/// the same command before the request (another subagent's) does not count.
pub fn started_in(ps_output: &str, claude: u32, needle: &str, max_age_secs: u64) -> bool {
    ps_output.lines().any(|line| {
        let mut fields = line.split_whitespace();
        let (Some(ppid), Some(elapsed)) = (fields.next(), fields.next()) else {
            return false;
        };
        if ppid.parse::<u32>().ok() != Some(claude)
            || elapsed_secs(elapsed).is_none_or(|age| age > max_age_secs + START_SLACK_SECS)
        {
            return false;
        }
        evaluated(line)
            .iter()
            .any(|command| trim_printed(command) == needle)
    })
}

/// The commands a `ps` line hands to `eval '…'`, single quotes put back (`'\''`).
fn evaluated(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("eval '") {
        rest = &rest[at + "eval '".len()..];
        let mut command = String::new();
        let mut closed = false;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("'\\''") {
                command.push('\'');
                rest = after;
            } else if let Some(after) = rest.strip_prefix('\'') {
                rest = after;
                closed = true;
                break;
            } else {
                let c = rest.chars().next().unwrap_or_default();
                command.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        if closed {
            found.push(command);
        }
    }
    found
}

/// Blanks off both ends of a command as `ps` prints it: spaces and the escaped tab, new line
/// and carriage return.
fn trim_printed(mut printed: &str) -> &str {
    const BLANKS: [&str; 4] = [" ", "\\011", "\\012", "\\015"];
    loop {
        let before = printed.len();
        for blank in BLANKS {
            printed = printed.strip_prefix(blank).unwrap_or(printed);
            printed = printed.strip_suffix(blank).unwrap_or(printed);
        }
        if printed.len() == before {
            return printed;
        }
    }
}

/// `ps`'s elapsed time, `[[dd-]hh:]mm:ss`, in seconds.
fn elapsed_secs(elapsed: &str) -> Option<u64> {
    let (days, clock) = match elapsed.split_once('-') {
        Some((days, clock)) => (days.parse::<u64>().ok()?, clock),
        None => (0, elapsed),
    };
    let mut secs = 0;
    for part in clock.split(':') {
        secs = secs * 60 + part.parse::<u64>().ok()?;
    }
    Some(days * 86_400 + secs)
}

/// Claude Code's process: the hook's parent, or its grandparent when the hook runs through a
/// shell (`sh -c`).
#[cfg(unix)]
pub fn claude_pid() -> Option<u32> {
    let parent = std::os::unix::process::parent_id();
    let (grandparent, name) = process(parent)?;
    let shells = ["sh", "bash", "zsh", "dash"];
    let base = name
        .rsplit('/')
        .next()
        .unwrap_or(&name)
        .trim_start_matches('-');
    if shells.contains(&base) {
        Some(grandparent)
    } else {
        Some(parent)
    }
}

#[cfg(not(unix))]
pub fn claude_pid() -> Option<u32> {
    None
}

/// A process's parent and program name.
#[cfg(unix)]
fn process(pid: u32) -> Option<(u32, String)> {
    let output = Command::new("/bin/ps")
        .args(["-o", "ppid=,comm=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let (ppid, name) = text.trim().split_once(char::is_whitespace)?;
    Some((ppid.trim().parse().ok()?, name.trim().to_string()))
}

/// Whether the command now runs under Claude Code, started at most `max_age_secs` ago.
pub fn started(claude: u32, needle: &str, max_age_secs: u64) -> bool {
    let Ok(output) = Command::new("/bin/ps")
        .args(["-A", "-ww", "-o", "ppid=,etime=,command="])
        .output()
    else {
        return false;
    };
    started_in(
        &String::from_utf8_lossy(&output.stdout),
        claude,
        needle,
        max_age_secs,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_bash_permission_requests_are_watched() {
        let bash = json!({"hook_event_name": "PermissionRequest", "tool_name": "Bash",
                          "tool_input": {"command": "cargo test"}});
        assert_eq!(bash_command(&bash).as_deref(), Some("cargo test"));
        let edit = json!({"hook_event_name": "PermissionRequest", "tool_name": "Edit",
                          "tool_input": {"file_path": "/a"}});
        assert_eq!(bash_command(&edit), None);
        let other = json!({"hook_event_name": "PostToolUse", "tool_name": "Bash",
                           "tool_input": {"command": "ls"}});
        assert_eq!(bash_command(&other), None);
    }

    #[test]
    fn finds_the_approved_command_among_claude_children() {
        // As `ps -A -ww -o ppid=,etime=,command=` prints it.
        let ps = "  53519 00:01 /bin/zsh -c source /Users/me/.claude/shell-snapshots/snapshot-zsh-1.sh 2>/dev/null || true && eval 'echo '\\''hi'\\'' && sleep 25' < /dev/null && pwd -P >| /tmp/claude-48c8-cwd\n  84395 00:01 sleep 25\n";
        let needle = needle("echo 'hi' && sleep 25");
        assert_eq!(needle, "echo 'hi' && sleep 25");
        assert!(started_in(ps, 53519, &needle, 5));
        assert!(
            !started_in(ps, 1, &needle, 5),
            "another Claude Code's child"
        );
        assert!(!started_in(ps, 53519, &super::needle("cargo test"), 5));
    }

    #[test]
    fn a_command_that_only_starts_the_same_does_not_count() {
        let long =
            "cd /work/project/scratch && cargo test --workspace -- --nocapture 2>&1 | tail -40";
        let other =
            "cd /work/project/scratch && cargo test --workspace -- --nocapture 2>&1 | grep FAIL";
        let ps = format!("  700 00:00 /bin/zsh -c eval '{other}' < /dev/null\n");
        assert!(!started_in(&ps, 700, &needle(long), 5));
        assert!(started_in(&ps, 700, &needle(other), 5));
        // Nor one longer than the asked command.
        let ps = format!("  700 00:00 /bin/zsh -c eval '{long} | wc -l' < /dev/null\n");
        assert!(!started_in(&ps, 700, &needle(long), 5));
    }

    #[test]
    fn the_same_command_already_running_does_not_count() {
        // Another subagent's `cargo test`, running for 3 minutes before the request.
        let ps = "  700 03:12 /bin/zsh -c eval 'cargo test' < /dev/null\n";
        assert!(!started_in(ps, 700, &needle("cargo test"), 4));
        let ps = "  700 00:04 /bin/zsh -c eval 'cargo test' < /dev/null\n";
        assert!(started_in(ps, 700, &needle("cargo test"), 4));
    }

    #[test]
    fn new_lines_read_as_ps_prints_them() {
        let command = "cat <<'EOF'\nfirst\tline\nEOF\n";
        let ps = "  700 00:00 /bin/zsh -c eval 'cat <<'\\''EOF'\\''\\012first\\011line\\012EOF\\012' < /dev/null\n";
        assert!(started_in(ps, 700, &needle(command), 5));
    }

    #[test]
    fn elapsed_times() {
        assert_eq!(elapsed_secs("00:07"), Some(7));
        assert_eq!(elapsed_secs("01:02:03"), Some(3723));
        assert_eq!(elapsed_secs("2-00:00:01"), Some(172_801));
        assert_eq!(elapsed_secs("x"), None);
    }
}

#[cfg(test)]
mod live {
    /// A command running under a real Claude Code: `MIRADOR_LIVE_CLAUDE_PID=<pid>
    /// MIRADOR_LIVE_COMMAND='<command>' cargo test -p mirador-hook -- --ignored live`.
    #[test]
    #[ignore]
    fn live_finds_a_running_command() {
        let pid: u32 = std::env::var("MIRADOR_LIVE_CLAUDE_PID")
            .unwrap()
            .parse()
            .unwrap();
        let command = std::env::var("MIRADOR_LIVE_COMMAND").unwrap();
        assert!(super::started(pid, &super::needle(&command), u64::MAX / 2));
        assert!(!super::started(
            pid,
            &super::needle("not running at all"),
            u64::MAX / 2
        ));
    }
}
