//! The editors and apps a Claude Code session can run in, and which one hosts each session.
//!
//! - **VS Code family** (Cursor, VS Code, Windsurf, VSCodium, Kiro, Antigravity, Trae…): the
//!   Claude Code extension runs in them. Mirador opens a workspace there, fills a prompt
//!   through the extension's link (`<scheme>://anthropic.claude-code/open`), and reads their
//!   « Open Recent ». Known ones come from the table below; any other fork installed on the Mac
//!   is found through its `product.json` (name, bundle, link scheme, command line, folders).
//! - **JetBrains IDEs**: Claude Code runs in their terminal. Mirador opens the folder there.
//! - **Terminals**: Mirador brings the terminal back.
//!
//! Which app hosts a session: the hook hands over a few variables of its environment
//! ([`HostEnv`]), resolved here ([`host_of`]).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    /// VS Code and its forks: the Claude Code extension.
    VsCode,
    JetBrains,
    Terminal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    /// `cursor`, `vscode`, `windsurf`, `jetbrains`, `iterm`…: stable, saved in the settings.
    pub id: String,
    /// « Cursor », « VS Code », « iTerm ».
    pub name: String,
    pub family: Family,
    /// macOS bundle identifiers (the first one is the app's).
    pub bundle_ids: Vec<String>,
    /// The extension's link scheme (`cursor`, `vscode`…); VS Code family only.
    pub url_scheme: Option<String>,
    /// The command line tool (`cursor`, `code`…).
    pub cli: Option<String>,
    /// Its folder in the configuration folder (`Cursor`, `Code`): « Open Recent » lives in
    /// `<config>/<data_dir>/User/globalStorage/state.vscdb`.
    pub data_dir: Option<String>,
    /// Its folder in the home folder (`.cursor`), with the extensions in `extensions/`.
    pub extensions_dir: Option<String>,
    /// Its window titles start with the folder (« mirador — main.rs »), not the file.
    pub folder_first_titles: bool,
    /// Where the app is, when found on this machine.
    pub app_path: Option<PathBuf>,
}

impl Editor {
    /// Opens a workspace and fills a prompt through the Claude Code extension.
    pub fn can_launch(&self) -> bool {
        self.family == Family::VsCode && self.url_scheme.is_some()
    }

    /// The bundle identifier `open -b` uses.
    pub fn bundle_id(&self) -> Option<&str> {
        self.bundle_ids.first().map(String::as_str)
    }

    /// `<config dir>/<data_dir>` (`~/Library/Application Support/Cursor` on macOS).
    pub fn data_path(&self) -> Option<PathBuf> {
        Some(dirs::config_dir()?.join(self.data_dir.as_deref()?))
    }

    /// The Claude Code extension is installed in this editor.
    pub fn has_claude_extension(&self, home: &Path) -> bool {
        let Some(dir) = &self.extensions_dir else {
            return false;
        };
        std::fs::read_dir(home.join(dir).join("extensions"))
            .map(|entries| {
                entries.flatten().any(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .starts_with("anthropic.claude-code-")
                })
            })
            .unwrap_or(false)
    }

    /// Found on this machine: its app, its configuration folder or its command line.
    pub fn is_installed(&self) -> bool {
        self.app_path.is_some() || self.data_path().is_some_and(|p| p.is_dir())
    }
}

struct Known {
    id: &'static str,
    name: &'static str,
    family: Family,
    bundle_ids: &'static [&'static str],
    url_scheme: Option<&'static str>,
    cli: Option<&'static str>,
    data_dir: Option<&'static str>,
    extensions_dir: Option<&'static str>,
    folder_first_titles: bool,
}

const fn vscode(
    id: &'static str,
    name: &'static str,
    bundle_ids: &'static [&'static str],
    scheme: &'static str,
    cli: &'static str,
    data_dir: &'static str,
    extensions_dir: &'static str,
) -> Known {
    Known {
        id,
        name,
        family: Family::VsCode,
        bundle_ids,
        url_scheme: Some(scheme),
        cli: Some(cli),
        data_dir: Some(data_dir),
        extensions_dir: Some(extensions_dir),
        folder_first_titles: false,
    }
}

const fn host(
    id: &'static str,
    name: &'static str,
    family: Family,
    bundle_ids: &'static [&'static str],
) -> Known {
    Known {
        id,
        name,
        family,
        bundle_ids,
        url_scheme: None,
        cli: None,
        data_dir: None,
        extensions_dir: None,
        folder_first_titles: false,
    }
}

/// Values read in each editor's `product.json` (the forks' own) where installed.
const KNOWN: &[Known] = &[
    vscode(
        "cursor",
        "Cursor",
        &["com.todesktop.230313mzl4w4u92"],
        "cursor",
        "cursor",
        "Cursor",
        ".cursor",
    ),
    vscode(
        "vscode",
        "VS Code",
        &["com.microsoft.VSCode"],
        "vscode",
        "code",
        "Code",
        ".vscode",
    ),
    vscode(
        "vscode-insiders",
        "VS Code Insiders",
        &["com.microsoft.VSCodeInsiders"],
        "vscode-insiders",
        "code-insiders",
        "Code - Insiders",
        ".vscode-insiders",
    ),
    vscode(
        "windsurf",
        "Windsurf",
        &["com.exafunction.windsurf"],
        "windsurf",
        "windsurf",
        "Windsurf",
        ".windsurf",
    ),
    vscode(
        "vscodium",
        "VSCodium",
        &["com.vscodium"],
        "vscodium",
        "codium",
        "VSCodium",
        ".vscode-oss",
    ),
    vscode(
        "kiro",
        "Kiro",
        &["dev.kiro.desktop"],
        "kiro",
        "kiro",
        "Kiro",
        ".kiro",
    ),
    Known {
        folder_first_titles: true,
        ..vscode(
            "antigravity",
            "Antigravity",
            &["com.google.antigravity"],
            "antigravity",
            "antigravity",
            "Antigravity",
            ".antigravity",
        )
    },
    vscode(
        "trae",
        "Trae",
        &["com.trae.app"],
        "trae",
        "trae",
        "Trae",
        ".trae",
    ),
    host(
        "jetbrains",
        "JetBrains",
        Family::JetBrains,
        &[
            "com.jetbrains.intellij",
            "com.jetbrains.intellij.ce",
            "com.jetbrains.pycharm",
            "com.jetbrains.pycharm.ce",
            "com.jetbrains.WebStorm",
            "com.jetbrains.PhpStorm",
            "com.jetbrains.goland",
            "com.jetbrains.rubymine",
            "com.jetbrains.CLion",
            "com.jetbrains.rider",
            "com.jetbrains.rustrover",
            "com.jetbrains.datagrip",
            "com.google.android.studio",
        ],
    ),
    host(
        "terminal",
        "Terminal",
        Family::Terminal,
        &["com.apple.Terminal"],
    ),
    host(
        "iterm",
        "iTerm",
        Family::Terminal,
        &["com.googlecode.iterm2"],
    ),
    host(
        "ghostty",
        "Ghostty",
        Family::Terminal,
        &["com.mitchellh.ghostty"],
    ),
    host(
        "warp",
        "Warp",
        Family::Terminal,
        &["dev.warp.Warp-Stable", "dev.warp.Warp"],
    ),
    host(
        "wezterm",
        "WezTerm",
        Family::Terminal,
        &["com.github.wez.wezterm"],
    ),
    host(
        "kitty",
        "kitty",
        Family::Terminal,
        &["net.kovidgoyal.kitty"],
    ),
    host(
        "alacritty",
        "Alacritty",
        Family::Terminal,
        &["org.alacritty"],
    ),
];

/// The default editor: the one Mirador started with.
pub const DEFAULT_EDITOR: &str = "cursor";

fn from_known(k: &Known) -> Editor {
    Editor {
        id: k.id.into(),
        name: k.name.into(),
        family: k.family,
        bundle_ids: k.bundle_ids.iter().map(|b| b.to_string()).collect(),
        url_scheme: k.url_scheme.map(str::to_string),
        cli: k.cli.map(str::to_string),
        data_dir: k.data_dir.map(str::to_string),
        extensions_dir: k.extensions_dir.map(str::to_string),
        folder_first_titles: k.folder_first_titles,
        app_path: None,
    }
}

/// What a VS Code fork's `Contents/Resources/app/product.json` says about it.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Product {
    name_short: Option<String>,
    name_long: Option<String>,
    application_name: Option<String>,
    data_folder_name: Option<String>,
    url_protocol: Option<String>,
    darwin_bundle_identifier: Option<String>,
}

/// The VS Code forks of these folders, with their `product.json`.
fn apps_in(folders: &[PathBuf]) -> Vec<(PathBuf, Product)> {
    let mut apps = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "app") {
                continue;
            }
            let product = std::fs::read_to_string(path.join("Contents/Resources/app/product.json"))
                .ok()
                .and_then(|text| serde_json::from_str::<Product>(&text).ok());
            if let Some(product) = product {
                apps.push((path, product));
            }
        }
    }
    apps
}

/// Every editor Mirador knows, those of this machine with their app: the table, completed
/// by the VS Code forks found in `/Applications` and `~/Applications` (macOS).
pub fn all(home: &Path) -> Vec<Editor> {
    let mut editors: Vec<Editor> = KNOWN.iter().map(from_known).collect();
    if cfg!(target_os = "macos") {
        let folders = [PathBuf::from("/Applications"), home.join("Applications")];
        for (path, product) in apps_in(&folders) {
            let Some(bundle) = product.darwin_bundle_identifier.clone() else {
                continue;
            };
            if let Some(editor) = editors.iter_mut().find(|e| e.bundle_ids.contains(&bundle)) {
                if editor.app_path.is_none() {
                    editor.app_path = Some(path);
                }
                continue;
            }
            // An unknown VS Code fork: described by its own product.json.
            let (Some(cli), Some(scheme), Some(data_dir)) = (
                product.application_name.clone(),
                product.url_protocol.clone(),
                product.name_short.clone(),
            ) else {
                continue;
            };
            if editors.iter().any(|e| e.id == cli) {
                continue;
            }
            editors.push(Editor {
                id: cli.clone(),
                name: product.name_long.clone().unwrap_or(data_dir.clone()),
                family: Family::VsCode,
                bundle_ids: vec![bundle],
                url_scheme: Some(scheme),
                cli: Some(cli),
                data_dir: Some(data_dir),
                extensions_dir: product.data_folder_name.clone(),
                folder_first_titles: false,
                app_path: Some(path),
            });
        }
    }
    editors
}

/// The editors of the VS Code family installed here (where a workspace can open).
pub fn installed_vscode_family(home: &Path) -> Vec<Editor> {
    all(home)
        .into_iter()
        .filter(|e| e.family == Family::VsCode && e.is_installed())
        .collect()
}

/// The editor of this id, installed or not; `None` when unknown.
pub fn by_id(home: &Path, id: &str) -> Option<Editor> {
    all(home).into_iter().find(|e| e.id == id)
}

/// The editor of this id from the built-in table only (no scan): tests, defaults.
pub fn known(id: &str) -> Option<Editor> {
    KNOWN.iter().find(|k| k.id == id).map(from_known)
}

/// The editor of this id among `editors`, or the default one.
pub fn by_id_or_default(editors: &[Editor], id: &str) -> Editor {
    editors
        .iter()
        .find(|e| e.id == id)
        .or_else(|| editors.iter().find(|e| e.id == DEFAULT_EDITOR))
        .cloned()
        .unwrap_or_else(|| from_known(&KNOWN[0]))
}

/// The editors a new conversation can start in, as « Lancer »'s menu lists them: `first` (the
/// project's editor, or the one of Réglages without a project), then the other `chosen` ones
/// (Réglages › Éditeurs) that are installed and whose Claude Code extension can receive the
/// request.
pub fn launch_choices(first: Editor, chosen: Vec<Editor>, home: &Path) -> Vec<Editor> {
    let mut list = vec![first];
    for editor in chosen {
        let fits =
            editor.can_launch() && editor.is_installed() && editor.has_claude_extension(home);
        if fits && !list.iter().any(|e| e.id == editor.id) {
            list.push(editor);
        }
    }
    list
}

/// What the hook hands over of its environment to tell the host app. Nothing secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostEnv {
    /// `__CFBundleIdentifier` (macOS): the app that started the chain of processes.
    pub bundle_id: Option<String>,
    /// `VSCODE_PID`: the editor's main process, in the VS Code family.
    pub vscode_pid: Option<String>,
    /// `VSCODE_IPC_HOOK`: a socket in the editor's own folder (`…/Application Support/Cursor/…`).
    pub ipc_hook: Option<String>,
    /// `TERM_PROGRAM`: `iTerm.app`, `Apple_Terminal`, `ghostty`, `WarpTerminal`, `vscode`…
    pub term_program: Option<String>,
    /// `TERMINAL_EMULATOR`: `JetBrains-JediTerm` in a JetBrains IDE.
    pub terminal_emulator: Option<String>,
}

impl HostEnv {
    /// From this process's environment (the hook's, inherited from Claude Code).
    pub fn from_environment() -> Self {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        Self {
            bundle_id: var("__CFBundleIdentifier"),
            vscode_pid: var("VSCODE_PID"),
            ipc_hook: var("VSCODE_IPC_HOOK"),
            term_program: var("TERM_PROGRAM"),
            terminal_emulator: var("TERMINAL_EMULATOR"),
        }
    }

    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// The id of the app hosting a session; `None` when nothing tells.
///
/// In order: the editor's own folder in `VSCODE_IPC_HOOK`, the program of `VSCODE_PID`
/// (`executable_of`), `__CFBundleIdentifier` (inherited: an editor started from a terminal may
/// carry the terminal's), then `TERMINAL_EMULATOR` and `TERM_PROGRAM`.
pub fn host_of(
    editors: &[Editor],
    env: &HostEnv,
    executable_of: impl Fn(&str) -> Option<PathBuf>,
) -> Option<String> {
    let vscode_family = || editors.iter().filter(|e| e.family == Family::VsCode);
    if let Some(hook) = &env.ipc_hook {
        let found = vscode_family().find(|e| {
            e.data_dir.as_deref().is_some_and(|dir| {
                hook.contains(&format!("/{dir}/")) || hook.contains(&format!("\\{dir}\\"))
            })
        });
        if let Some(editor) = found {
            return Some(editor.id.clone());
        }
    }
    if let Some(program) = env.vscode_pid.as_deref().and_then(&executable_of) {
        let text = program.to_string_lossy();
        let found = vscode_family().find(|e| {
            e.app_path
                .as_ref()
                .is_some_and(|app| program.starts_with(app))
                || text.contains(&format!(
                    "/{}.app/",
                    e.data_dir.as_deref().unwrap_or("\u{0}")
                ))
                || program.file_stem().is_some_and(|stem| {
                    Some(stem.to_string_lossy().to_lowercase()) == e.cli.clone()
                })
        });
        if let Some(editor) = found {
            return Some(editor.id.clone());
        }
    }
    if let Some(bundle) = &env.bundle_id {
        let lower = bundle.to_ascii_lowercase();
        let found = editors.iter().find(|e| {
            e.bundle_ids.iter().any(|b| b.eq_ignore_ascii_case(bundle))
                || (e.family == Family::JetBrains && lower.starts_with("com.jetbrains."))
        });
        if let Some(editor) = found {
            return Some(editor.id.clone());
        }
    }
    if env
        .terminal_emulator
        .as_deref()
        .is_some_and(|t| t.starts_with("JetBrains"))
    {
        return Some("jetbrains".into());
    }
    let terminal = match env.term_program.as_deref()? {
        "Apple_Terminal" => "terminal",
        "iTerm.app" => "iterm",
        "ghostty" => "ghostty",
        "WarpTerminal" => "warp",
        "WezTerm" => "wezterm",
        "kitty" => "kitty",
        "alacritty" => "alacritty",
        _ => return None,
    };
    Some(terminal.into())
}

/// The program of a process (macOS: `ps`, Linux: `/proc`); `None` elsewhere or when gone.
pub fn executable_of(pid: &str) -> Option<PathBuf> {
    let pid: u32 = pid.trim().parse().ok()?;
    if cfg!(target_os = "linux") {
        return std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    }
    if cfg!(target_os = "macos") {
        let output = std::process::Command::new("/bin/ps")
            .args(["-o", "comm=", "-p", &pid.to_string()])
            .output()
            .ok()?;
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return (!path.is_empty()).then(|| PathBuf::from(path));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editors() -> Vec<Editor> {
        let mut all: Vec<Editor> = KNOWN.iter().map(from_known).collect();
        all[0].app_path = Some("/Applications/Cursor.app".into());
        all
    }

    #[test]
    fn launch_choices_keep_the_first_then_the_editors_that_can_take_the_request() {
        let home = tempfile::tempdir().unwrap();
        let with_extension = |id: &str| {
            let mut editor = known(id).unwrap();
            editor.app_path = Some(format!("/Applications/{id}.app").into());
            let dir = home
                .path()
                .join(editor.extensions_dir.clone().unwrap())
                .join("extensions/anthropic.claude-code-2.1.0");
            std::fs::create_dir_all(dir).unwrap();
            editor
        };
        let cursor = with_extension("cursor");
        let kiro = with_extension("kiro");
        let mut windsurf = known("windsurf").unwrap();
        windsurf.app_path = Some("/Applications/Windsurf.app".into());
        let vscode = known("vscode").unwrap();
        let chosen = vec![cursor.clone(), windsurf, kiro, vscode];

        let ids: Vec<String> = launch_choices(cursor, chosen, home.path())
            .into_iter()
            .map(|e| e.id)
            .collect();
        // Cursor once, Kiro after it; Windsurf has no extension, VS Code is not installed.
        assert_eq!(ids, ["cursor", "kiro"]);
    }

    #[test]
    fn tells_the_host_from_the_editor_folder_first() {
        let env = HostEnv {
            // Started with `cursor .` from iTerm: the bundle is iTerm's, the folder Cursor's.
            bundle_id: Some("com.googlecode.iterm2".into()),
            ipc_hook: Some("/Users/me/Library/Application Support/Cursor/3.23-main.sock".into()),
            ..HostEnv::default()
        };
        assert_eq!(
            host_of(&editors(), &env, |_| None).as_deref(),
            Some("cursor")
        );
    }

    #[test]
    fn then_the_editor_process_then_the_bundle_then_the_terminal() {
        let by_pid = HostEnv {
            vscode_pid: Some("691".into()),
            ..HostEnv::default()
        };
        let cursor = |_: &str| {
            Some(PathBuf::from(
                "/Applications/Cursor.app/Contents/MacOS/Cursor",
            ))
        };
        assert_eq!(
            host_of(&editors(), &by_pid, cursor).as_deref(),
            Some("cursor")
        );
        let windsurf = |_: &str| {
            Some(PathBuf::from(
                "/Applications/Windsurf.app/Contents/MacOS/Electron",
            ))
        };
        assert_eq!(
            host_of(&editors(), &by_pid, windsurf).as_deref(),
            Some("windsurf")
        );

        let kiro = HostEnv {
            bundle_id: Some("dev.kiro.desktop".into()),
            ..HostEnv::default()
        };
        assert_eq!(
            host_of(&editors(), &kiro, |_| None).as_deref(),
            Some("kiro")
        );
        let pycharm = HostEnv {
            bundle_id: Some("com.jetbrains.pycharm".into()),
            terminal_emulator: Some("JetBrains-JediTerm".into()),
            ..HostEnv::default()
        };
        assert_eq!(
            host_of(&editors(), &pycharm, |_| None).as_deref(),
            Some("jetbrains")
        );
        let ghostty = HostEnv {
            term_program: Some("ghostty".into()),
            ..HostEnv::default()
        };
        assert_eq!(
            host_of(&editors(), &ghostty, |_| None).as_deref(),
            Some("ghostty")
        );
        let unknown = HostEnv {
            term_program: Some("vscode".into()),
            ..HostEnv::default()
        };
        assert_eq!(host_of(&editors(), &unknown, |_| None), None);
    }

    #[test]
    fn only_the_vscode_family_can_launch_and_unknown_ids_fall_back() {
        let all = editors();
        assert!(all.iter().find(|e| e.id == "kiro").unwrap().can_launch());
        assert!(!all.iter().find(|e| e.id == "iterm").unwrap().can_launch());
        assert_eq!(by_id_or_default(&all, "zed").id, "cursor");
        assert_eq!(by_id_or_default(&all, "windsurf").name, "Windsurf");
        assert!(
            all.iter()
                .find(|e| e.id == "antigravity")
                .unwrap()
                .folder_first_titles
        );
    }

    #[test]
    fn reads_a_fork_product_json() {
        let product: Product = serde_json::from_str(
            r#"{"nameShort":"Kiro","nameLong":"Kiro","applicationName":"kiro","dataFolderName":".kiro","urlProtocol":"kiro","darwinBundleIdentifier":"dev.kiro.desktop"}"#,
        )
        .unwrap();
        assert_eq!(product.url_protocol.as_deref(), Some("kiro"));
        assert_eq!(product.data_folder_name.as_deref(), Some(".kiro"));
    }

    /// This Mac's editors: `cargo test -p mirador-core -- --ignored --nocapture live_editors`.
    #[test]
    #[ignore]
    fn live_editors() {
        let home = crate::paths::home();
        for e in all(&home).iter().filter(|e| e.is_installed()) {
            println!(
                "{} ({}) {:?} app={:?} claude={}",
                e.name,
                e.id,
                e.family,
                e.app_path,
                e.has_claude_extension(&home)
            );
        }
    }
}
