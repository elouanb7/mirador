//! The command line of a hosted session: the user's own `claude`, interactive (no `-p`, no
//! Agent SDK), in the project's folder, with the user's login environment.

use super::HostedError;
use crate::chat_tools::compose::SessionChoice;
use crate::model::PermissionMode;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// What to start in the pseudo-terminal. The integration tests start a harmless program with
/// it instead of `claude`. Its keeper reads it as JSON on its stdin (`keeper`): never on a
/// command line, where the environment would show to every process.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Spawn {
    /// The session id Claude Code is told to use: how Mirador links the process to its
    /// transcript and to the hooks' events.
    pub session_id: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// The whole environment (nothing else is inherited).
    pub env: Vec<(String, String)>,
    /// Set for a terminal of the user's ([`crate::terminals`]), with the size of its view;
    /// `None` for Claude Code, whose screen has one size for life.
    #[serde(default)]
    pub terminal: Option<crate::terminals::Size>,
}

/// A new session id: Claude Code takes any UUID (`claude --session-id <uuid>`, read in
/// `claude --help`, version 2.1.336).
pub fn new_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// `claude --session-id <id> -- <prompt>`: an interactive session (the REPL Claude Code shows
/// in a terminal) that submits the user's first message itself once it is ready, after its own
/// setup screens (folder trust, first run). Passing it there rather than typing it means
/// nothing can land in one of those screens by mistake. `--` keeps a message that starts with
/// `-` from being read as an option. The model and the effort picked go as options, for this
/// session only.
pub fn claude_args(session_id: &str, prompt: &str, choice: &SessionChoice) -> Vec<String> {
    let mut args = vec!["--session-id".to_string(), session_id.to_string()];
    args.extend(choice.launch_args());
    args.extend(["--".to_string(), prompt.to_string()]);
    args
}

/// `claude --resume <id>`: the same conversation goes on, under the same id (no
/// `--fork-session`), in the interactive session; nothing is typed into it. In `mode` when
/// given: without it, Claude Code goes back to its own setting, maybe freer than the session was.
/// Likewise its effort, which Claude Code does not take up again (it keeps the model).
pub fn claude_resume_args(session_id: &str, choice: &SessionChoice) -> Vec<String> {
    let mut args = vec!["--resume".to_string(), session_id.to_string()];
    args.extend(choice.launch_args());
    args
}

/// The permission mode a command line asks for.
pub fn mode_in(args: &[String]) -> Option<PermissionMode> {
    let options = args.split(|arg| arg == "--").next()?;
    let at = options.iter().position(|arg| arg == "--permission-mode")?;
    PermissionMode::parse(options.get(at + 1)?)
}

/// Variables that must not reach the hosted session: a parent Claude Code (`claude` refuses
/// to nest), an editor or terminal Mirador itself was started from (the hook would take the
/// session for theirs), the shell's own folder.
const DROPPED: [&str; 14] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SSE_PORT",
    "ENABLE_IDE_INTEGRATION",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "TERM_SESSION_ID",
    "TERMINAL_EMULATOR",
    "ITERM_SESSION_ID",
    "TMUX",
    "STY",
    "PWD",
    "OLDPWD",
    "SHLVL",
];
const DROPPED_PREFIXES: [&str; 2] = ["VSCODE_", "CURSOR_"];

/// The session's environment: the login environment without [`DROPPED`], as a terminal that
/// draws in 256 colors.
pub fn session_env(base: impl IntoIterator<Item = (String, String)>) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = base
        .into_iter()
        .filter(|(key, _)| {
            !key.is_empty()
                && key != "_"
                && !DROPPED.contains(&key.as_str())
                && !DROPPED_PREFIXES.iter().any(|p| key.starts_with(p))
                && key != "TERM"
                && key != "COLORTERM"
        })
        .collect();
    env.push(("TERM".into(), "xterm-256color".into()));
    env.push(("COLORTERM".into(), "truecolor".into()));
    env.sort();
    env.dedup_by(|a, b| a.0 == b.0);
    env
}

/// The `claude` of this machine: in the login environment's `PATH` first, then where the
/// installers put it (`picker::haiku::claude_candidates`).
pub fn find_claude(path_var: Option<&OsStr>, home: &Path) -> Option<PathBuf> {
    crate::picker::haiku::claude_candidates(home, path_var)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// Everything to start Claude Code for `prompt` in `folder`. Reads the login environment the
/// first time (up to a few seconds): call it off the interface's thread.
pub fn claude_spawn(
    folder: &Path,
    prompt: &str,
    choice: &SessionChoice,
) -> Result<Spawn, HostedError> {
    let session_id = new_session_id();
    let args = claude_args(&session_id, prompt, choice);
    spawn_in(folder, session_id, args)
}

/// Everything to resume the conversation `session_id` in `folder` (« Continuer dans
/// Mirador »). Same environment as [`claude_spawn`]: call it off the interface's thread.
pub fn claude_resume_spawn(
    folder: &Path,
    session_id: &str,
    choice: &SessionChoice,
) -> Result<Spawn, HostedError> {
    spawn_in(
        folder,
        session_id.to_string(),
        claude_resume_args(session_id, choice),
    )
}

fn spawn_in(folder: &Path, session_id: String, args: Vec<String>) -> Result<Spawn, HostedError> {
    if !folder.is_dir() {
        return Err(HostedError::NoFolder(folder.to_path_buf()));
    }
    let base = super::login_env::login_environment();
    let path_var = base
        .iter()
        .find(|(key, _)| key == "PATH")
        .map(|(_, value)| std::ffi::OsString::from(value));
    let program = find_claude(path_var.as_deref(), &crate::paths::home())
        .ok_or(HostedError::ClaudeCodeMissing)?;
    Ok(Spawn {
        args,
        session_id,
        program,
        cwd: folder.to_path_buf(),
        env: env_in(folder, base),
        terminal: None,
    })
}

/// [`session_env`] of what runs in `folder`: in a copy, its own ports (`PORT`) and where it is,
/// over the user's.
pub(crate) fn env_in(folder: &Path, base: Vec<(String, String)>) -> Vec<(String, String)> {
    let own = crate::isolation::copy_environment(folder);
    let mut base: Vec<(String, String)> = base
        .into_iter()
        .filter(|(key, _)| !own.iter().any(|(mine, _)| mine == key))
        .collect();
    base.extend(own);
    session_env(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_interactive() {
        let args = claude_args("0a1b", "-v ? Corrige le bug", &SessionChoice::default());
        assert_eq!(args, ["--session-id", "0a1b", "--", "-v ? Corrige le bug"]);
        assert!(
            !args.iter().any(|a| a == "-p" || a == "--print"),
            "never -p"
        );
        assert_eq!(
            claude_resume_args("0a1b", &SessionChoice::default()),
            ["--resume", "0a1b"]
        );
        let as_it_was = SessionChoice {
            effort: Some("low".into()),
            permission_mode: Some(PermissionMode::Supervised),
            ..SessionChoice::default()
        };
        assert_eq!(
            claude_resume_args("0a1b", &as_it_was),
            [
                "--resume",
                "0a1b",
                "--effort",
                "low",
                "--permission-mode",
                "default"
            ]
        );
        let picked = SessionChoice {
            model: Some("opus".into()),
            effort: Some("high".into()),
            ..SessionChoice::default()
        };
        assert_eq!(
            claude_args("0a1b", "Bonjour", &picked),
            [
                "--session-id",
                "0a1b",
                "--model",
                "opus",
                "--effort",
                "high",
                "--",
                "Bonjour"
            ]
        );
        let free = SessionChoice {
            permission_mode: Some(PermissionMode::FullAccess),
            ..SessionChoice::default()
        };
        let args = claude_args("0a1b", "--permission-mode plan", &free);
        assert_eq!(mode_in(&args), Some(PermissionMode::FullAccess));
        // What the user wrote is no option.
        let plain = claude_args("0a1b", "--permission-mode", &SessionChoice::default());
        assert_eq!(mode_in(&plain), None);
        let id = new_session_id();
        assert!(uuid::Uuid::parse_str(&id).is_ok() && id.len() == 36);
        assert_ne!(id, new_session_id());
    }

    #[test]
    fn the_environment_leaves_out_what_would_mislead() {
        let base = [
            ("PATH", "/opt/homebrew/bin:/usr/bin"),
            ("HOME", "/Users/someone"),
            ("CLAUDECODE", "1"),
            ("VSCODE_PID", "42"),
            ("TERM_PROGRAM", "iTerm.app"),
            ("TERM", "dumb"),
            ("PWD", "/Users/someone"),
            ("_", "/usr/bin/env"),
            ("ANTHROPIC_BASE_URL", "https://example.invalid"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()));
        let env = session_env(base);
        let get = |key: &str| env.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        assert_eq!(get("PATH"), Some("/opt/homebrew/bin:/usr/bin"));
        assert_eq!(
            get("ANTHROPIC_BASE_URL"),
            Some("https://example.invalid"),
            "the user's own settings stay"
        );
        assert_eq!(get("TERM"), Some("xterm-256color"));
        assert_eq!(get("COLORTERM"), Some("truecolor"));
        for gone in ["CLAUDECODE", "VSCODE_PID", "TERM_PROGRAM", "PWD", "_"] {
            assert_eq!(get(gone), None, "{gone}");
        }
    }

    #[test]
    fn finds_claude_in_the_path_first() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let claude = bin.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&claude, "").unwrap();
        let path = std::env::join_paths([bin.clone()]).unwrap();
        assert_eq!(find_claude(Some(&path), dir.path()), Some(claude));
        assert_eq!(
            find_claude(None, &dir.path().join("nobody")).filter(|p| p.starts_with(dir.path())),
            None
        );
    }

    #[test]
    fn a_missing_folder_is_refused() {
        assert!(matches!(
            claude_spawn(
                Path::new("/nonexistent/mirador-hosted"),
                "Bonjour",
                &SessionChoice::default()
            ),
            Err(HostedError::NoFolder(_))
        ));
        assert!(matches!(
            claude_resume_spawn(
                Path::new("/nonexistent/mirador-hosted"),
                "0a1b",
                &SessionChoice::default()
            ),
            Err(HostedError::NoFolder(_))
        ));
    }
}
