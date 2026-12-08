//! A permission answered in the editor while the hook waits.
//!
//! Claude Code does not stop the hook then: it lets it run until the tool ends (minutes for a
//! long command), and Mirador would show the request all along. For a Bash call, the approved
//! command starts at once in a shell that Claude Code spawns itself
//! (`/bin/zsh -c source … && eval '<command>' < /dev/null && pwd -P >| …`). Seeing that shell
//! among Claude Code's children tells the request is settled. Read with `ps`; Unix only.

use serde_json::Value;
use std::process::Command;
use std::time::Duration;

/// How often Claude Code's children are listed while the hook waits.
pub const POLL: Duration = Duration::from_millis(700);
/// The first characters of the command looked for (enough to tell it apart).
const PREFIX_CHARS: usize = 80;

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

/// What the shell's arguments hold for this command: `eval '` then the command, single quotes
/// escaped the shell's way (`'\''`), cut to its first characters.
pub fn needle(command: &str) -> String {
    let start: String = command.chars().take(PREFIX_CHARS).collect();
    format!("eval '{}", start.replace('\'', r"'\''"))
}

/// Whether `ps` lines (`<ppid> <command…>`) show a child of `claude` running the command.
pub fn started_in(ps_output: &str, claude: u32, needle: &str) -> bool {
    ps_output.lines().any(|line| {
        let line = line.trim_start();
        let Some((ppid, command)) = line.split_once(char::is_whitespace) else {
            return false;
        };
        ppid.parse::<u32>().ok() == Some(claude) && command.contains(needle)
    })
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

/// Whether the command now runs under Claude Code.
pub fn started(claude: u32, needle: &str) -> bool {
    let Ok(output) = Command::new("/bin/ps")
        .args(["-A", "-ww", "-o", "ppid=,command="])
        .output()
    else {
        return false;
    };
    started_in(&String::from_utf8_lossy(&output.stdout), claude, needle)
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
        // As `ps -A -ww -o ppid=,command=` prints it.
        let ps = "  53519 /bin/zsh -c source /Users/me/.claude/shell-snapshots/snapshot-zsh-1.sh 2>/dev/null || true && eval 'echo '\\''hi'\\'' && sleep 25' < /dev/null && pwd -P >| /tmp/claude-48c8-cwd\n  84395 sleep 25\n";
        let needle = needle("echo 'hi' && sleep 25");
        assert_eq!(needle, "eval 'echo '\\''hi'\\'' && sleep 25");
        assert!(started_in(ps, 53519, &needle));
        assert!(!started_in(ps, 1, &needle), "another Claude Code's child");
        assert!(!started_in(ps, 53519, &super::needle("cargo test")));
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
        assert!(super::started(pid, &super::needle(&command)));
        assert!(!super::started(pid, &super::needle("not running at all")));
    }
}
