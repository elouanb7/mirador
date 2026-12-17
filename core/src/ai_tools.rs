//! The AI tools Mirador works with (Réglages › Outils d'IA): Claude Code and Codex, each found
//! on this machine or not, with what Mirador does with it; then the tools it does not follow
//! yet, shown « À venir ».
//!
//! Found means its command line in the `PATH` or an usual install folder, its folder
//! (`~/.claude`, `~/.codex`), or its Mac app. Nothing is started: a few `stat` calls.

use crate::present;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// One tool of Réglages › Outils d'IA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiTool {
    /// `claude-code`, `codex`, `gemini-cli`…: stable.
    pub id: String,
    /// « Claude Code », « Codex ».
    pub name: String,
    /// Found on this machine. Always false for a tool to come.
    pub installed: bool,
    /// Not followed by Mirador yet: shown greyed, « À venir ».
    pub upcoming: bool,
    /// « Installé », « Non installé », « À venir ».
    pub state: String,
    /// What Mirador does with it, in one sentence; `None` for a tool to come.
    pub role: Option<String>,
    /// Its folder, as `~/.codex`; `None` for a tool to come.
    pub folder: Option<String>,
    /// Its Mac app when found (`/Applications/Codex.app`): its icon stands for the tool.
    pub app_path: Option<PathBuf>,
    /// The bundle identifier of that app, to find it elsewhere.
    pub bundle_id: Option<String>,
}

/// The ids of the tools Mirador follows.
pub const CLAUDE_CODE: &str = "claude-code";
pub const CODEX: &str = "codex";

/// The Claude app (Claude Code runs in it too): its icon stands for Claude Code.
const CLAUDE_APP: (&str, &str) = ("Claude", "com.anthropic.claudefordesktop");
/// OpenAI's Codex app.
const CODEX_APP: (&str, &str) = ("Codex", "com.openai.codex");

/// The tools to come, in this order: (id, name).
const UPCOMING: [(&str, &str); 12] = [
    ("opencode", "OpenCode"),
    ("gemini-cli", "Gemini CLI"),
    ("cursor-agent", "Cursor Agent"),
    ("mistral-vibe", "Mistral Vibe"),
    ("kimi-code", "Kimi Code"),
    ("grok-cli", "Grok CLI"),
    ("hermes", "Hermes"),
    ("muse-code", "Muse Code"),
    ("devin", "Devin"),
    ("fx", "fx"),
    ("antigravity", "Antigravity"),
    ("copilot-cli", "GitHub Copilot CLI"),
];

/// Where Mirador looks, so the tests can point elsewhere.
#[derive(Debug, Clone)]
pub struct Places {
    pub home: PathBuf,
    /// `~/.claude`.
    pub claude_home: PathBuf,
    /// `$CODEX_HOME`, else `~/.codex`.
    pub codex_home: PathBuf,
    /// The `PATH` variable.
    pub path_var: Option<std::ffi::OsString>,
    /// The folders with the Mac apps (`/Applications`, `~/Applications`); empty elsewhere.
    pub app_folders: Vec<PathBuf>,
}

impl Places {
    /// This machine's.
    pub fn here() -> Self {
        let home = crate::paths::home();
        let app_folders = if cfg!(target_os = "macos") {
            vec![PathBuf::from("/Applications"), home.join("Applications")]
        } else {
            Vec::new()
        };
        Self {
            claude_home: crate::paths::claude_home(),
            codex_home: crate::codex::home(),
            path_var: std::env::var_os("PATH"),
            app_folders,
            home,
        }
    }
}

/// Every tool of Réglages › Outils d'IA, those Mirador follows first.
pub fn all(places: &Places) -> Vec<AiTool> {
    let found = |name: &str| {
        cli_candidates(name, &places.home, places.path_var.as_deref())
            .into_iter()
            .any(|candidate| candidate.is_file())
    };
    let app = |(name, _): (&str, &str)| {
        places
            .app_folders
            .iter()
            .map(|folder| folder.join(format!("{name}.app")))
            .find(|path| path.is_dir())
    };
    let claude_app = app(CLAUDE_APP);
    let codex_app = app(CODEX_APP);
    let mut tools = vec![
        followed(
            CLAUDE_CODE,
            "Claude Code",
            found("claude") || places.claude_home.is_dir(),
            tr!(
                "Ses demandes et ses questions arrivent dans l’encoche ; ses sessions se rangent par workspace et se suivent dans le chat."
            )
            .to_string(),
            &places.claude_home,
            claude_app,
            CLAUDE_APP.1,
        ),
        followed(
            CODEX,
            "Codex",
            found("codex") || places.codex_home.is_dir() || codex_app.is_some(),
            tr!(
                "Ses sessions s’affichent à côté de celles de Claude Code, en lecture seule : rien ne lui est envoyé."
            )
            .to_string(),
            &places.codex_home,
            codex_app,
            CODEX_APP.1,
        ),
    ];
    tools.extend(UPCOMING.iter().map(|(id, name)| AiTool {
        id: (*id).to_string(),
        name: (*name).to_string(),
        installed: false,
        upcoming: true,
        state: trc!("outil d’IA", "À venir").to_string(),
        role: None,
        folder: None,
        app_path: None,
        bundle_id: None,
    }));
    tools
}

fn followed(
    id: &str,
    name: &str,
    installed: bool,
    role: String,
    folder: &Path,
    app_path: Option<PathBuf>,
    bundle_id: &str,
) -> AiTool {
    AiTool {
        id: id.to_string(),
        name: name.to_string(),
        installed,
        upcoming: false,
        state: if installed {
            tr!("Installé").to_string()
        } else {
            tr!("Non installé").to_string()
        },
        role: Some(role),
        folder: Some(present::tilde(&folder.to_string_lossy())),
        app_path,
        bundle_id: Some(bundle_id.to_string()),
    }
}

/// Where a command line tool `name` may be: the `PATH`, then the usual install folders (a Mac
/// app started from the Dock does not get the shell's `PATH`).
pub fn cli_candidates(name: &str, home: &Path, path_var: Option<&OsStr>) -> Vec<PathBuf> {
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut candidates: Vec<PathBuf> = path_var
        .map(|path| {
            std::env::split_paths(path)
                .map(|dir| dir.join(&name))
                .collect()
        })
        .unwrap_or_default();
    for dir in [".local/bin", ".claude/local", ".npm-global/bin", ".bun/bin"] {
        candidates.push(home.join(dir).join(&name));
    }
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        candidates.push(Path::new(dir).join(&name));
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(dir: &Path) -> Places {
        Places {
            home: dir.join("home"),
            claude_home: dir.join("home/.claude"),
            codex_home: dir.join("home/.codex"),
            path_var: Some(dir.join("bin").into_os_string()),
            app_folders: vec![dir.join("Applications")],
        }
    }

    fn tool<'a>(tools: &'a [AiTool], id: &str) -> &'a AiTool {
        tools.iter().find(|t| t.id == id).unwrap()
    }

    #[test]
    fn nothing_found_on_an_empty_machine() {
        let dir = tempfile::tempdir().unwrap();
        let tools = all(&places(dir.path()));
        let ids: Vec<&str> = tools.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "claude-code",
                "codex",
                "opencode",
                "gemini-cli",
                "cursor-agent",
                "mistral-vibe",
                "kimi-code",
                "grok-cli",
                "hermes",
                "muse-code",
                "devin",
                "fx",
                "antigravity",
                "copilot-cli"
            ]
        );
        for followed in &tools[..2] {
            assert!(!followed.installed && !followed.upcoming);
            assert_eq!(followed.state, "Non installé");
            assert!(followed.role.is_some() && followed.app_path.is_none());
        }
        for upcoming in &tools[2..] {
            assert!(upcoming.upcoming && !upcoming.installed);
            assert_eq!(upcoming.state, "À venir");
            assert_eq!(upcoming.role, None);
        }
    }

    #[test]
    fn a_tool_is_found_by_its_command_its_folder_or_its_app() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        std::fs::create_dir_all(dir.path().join("bin")).unwrap();
        // As on the machine: `claude.exe` on Windows.
        let command = format!("claude{}", std::env::consts::EXE_SUFFIX);
        std::fs::write(dir.path().join("bin").join(command), "").unwrap();
        let tools = all(&places);
        assert!(tool(&tools, CLAUDE_CODE).installed, "the command line");
        assert_eq!(tool(&tools, CLAUDE_CODE).state, "Installé");
        assert!(!tool(&tools, CODEX).installed);

        std::fs::create_dir_all(&places.codex_home).unwrap();
        assert!(tool(&all(&places), CODEX).installed, "its folder");

        std::fs::remove_dir(&places.codex_home).unwrap();
        let app = dir.path().join("Applications/Codex.app");
        std::fs::create_dir_all(&app).unwrap();
        let tools = all(&places);
        assert!(tool(&tools, CODEX).installed, "its app");
        assert_eq!(tool(&tools, CODEX).app_path.as_deref(), Some(app.as_path()));
    }

    #[test]
    fn the_command_line_is_looked_for_past_the_path() {
        let home = Path::new("/Users/someone");
        let candidates = cli_candidates("codex", home, None);
        let exe = std::env::consts::EXE_SUFFIX;
        assert!(candidates.contains(&home.join(format!(".local/bin/codex{exe}"))));
        assert!(candidates.contains(&PathBuf::from(format!("/opt/homebrew/bin/codex{exe}"))));
    }
}
