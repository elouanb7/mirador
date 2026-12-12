//! The user's login environment. A Mac app started from the Dock gets a bare one (no `PATH`
//! from `.zshrc`, no `nvm`, no proxy): the hosted session must get what a terminal gets, as
//! the editors do when they start (they ask the login shell, as here).
//!
//! The login shell (`$SHELL -l -i`) prints its environment between two markers; anything its
//! start files print around them is left out. Read once, within a few seconds; when it fails,
//! Mirador's own environment stands in.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc;
use std::time::Duration;

/// Past this, the shell is stopped and Mirador's environment stands in.
const TIMEOUT: Duration = Duration::from_secs(6);
/// Around the environment, in the shell's output.
const MARKER: &str = "__MIRADOR_LOGIN_ENV__";

/// The login environment, read once per run of Mirador.
pub fn login_environment() -> Vec<(String, String)> {
    static CACHE: OnceLock<Vec<(String, String)>> = OnceLock::new();
    CACHE.get_or_init(read).clone()
}

fn read() -> Vec<(String, String)> {
    let own = || std::env::vars().collect::<Vec<_>>();
    if !cfg!(unix) {
        // Windows: a desktop app gets the user's environment already.
        return own();
    }
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/zsh".to_string());
    match from_shell(&shell) {
        Some(env) if env.iter().any(|(k, _)| k == "PATH") => env,
        _ => {
            eprintln!("mirador: hosted: login environment unreadable, Mirador's own is used");
            own()
        }
    }
}

/// The shell's environment, `None` when it fails or takes too long.
fn from_shell(shell: &str) -> Option<Vec<(String, String)>> {
    let mut command = Command::new(shell);
    command.args(["-l", "-i", "-c", &dump_script()]);
    dump(command)
}

/// Prints the environment between the two markers.
fn dump_script() -> String {
    format!("printf '%s' {MARKER}; /usr/bin/env -0; printf '%s' {MARKER}")
}

/// Runs `command` (a shell running `dump_script`) and reads what it prints.
fn dump(mut command: Command) -> Option<Vec<(String, String)>> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // Started from a Claude Code session, the shell's start files might behave otherwise.
        .env_remove("CLAUDECODE")
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stdout.read_to_end(&mut output);
        let _ = sender.send(output);
    });
    let output = receiver.recv_timeout(TIMEOUT).ok();
    let _ = child.kill();
    let _ = child.wait();
    parse_dump(&output?)
}

/// The variables between the two markers of `output` (`env -0`: `KEY=value` separated by NUL
/// bytes, values may hold line breaks).
pub fn parse_dump(output: &[u8]) -> Option<Vec<(String, String)>> {
    let text = String::from_utf8_lossy(output);
    let start = text.find(MARKER)? + MARKER.len();
    let end = start + text[start..].find(MARKER)?;
    let vars: Vec<(String, String)> = text[start..end]
        .split('\0')
        .filter_map(|entry| {
            let (key, value) = entry.split_once('=')?;
            let valid =
                !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
            valid.then(|| (key.to_string(), value.to_string()))
        })
        .collect();
    (!vars.is_empty()).then_some(vars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_variables_between_the_markers() {
        let output = format!(
            "Last login: today\n{MARKER}PATH=/opt/homebrew/bin:/usr/bin\0HOME=/Users/someone\0MULTI=a\nb\0=broken\0BAD KEY=x\0{MARKER}\nbye"
        );
        let vars = parse_dump(output.as_bytes()).unwrap();
        assert_eq!(
            vars,
            vec![
                ("PATH".to_string(), "/opt/homebrew/bin:/usr/bin".to_string()),
                ("HOME".to_string(), "/Users/someone".to_string()),
                ("MULTI".to_string(), "a\nb".to_string()),
            ]
        );
        assert_eq!(parse_dump(b"no markers"), None);
        assert_eq!(parse_dump(format!("{MARKER}{MARKER}").as_bytes()), None);
    }

    /// A real shell, without its start files: they belong to the machine (a CI runner's
    /// login shell came back without `PATH`), the test checks the markers and the reading.
    #[cfg(unix)]
    #[test]
    fn a_shell_gives_its_environment() {
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", &dump_script()])
            .env("MIRADOR_TEST_VAR", "a b");
        let vars = dump(command).expect("environment");
        assert!(vars.contains(&("MIRADOR_TEST_VAR".to_string(), "a b".to_string())));
    }
}
