//! Opens a workspace in the editor (cahier des charges, « Ouvrir le bon workspace »).
//!
//! On macOS `open -a Cursor <path>` opens the window if it does not exist and brings it back
//! otherwise. Elsewhere the editor's command line does the same. Putting a precise window in
//! front (Accessibility, `SetForegroundWindow`, X11) comes with the command bar step.

use crate::editors::Family;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub use crate::editors::Editor;

/// Opens a folder or a `.code-workspace`, reusing its window when it is already open. A terminal
/// is only brought back.
pub fn open_workspace(editor: &Editor, path: &Path) -> io::Result<()> {
    let terminal = editor.family == crate::editors::Family::Terminal;
    let mut command = if cfg!(target_os = "macos") {
        let mut c = crate::util::command("open");
        match editor.bundle_id() {
            Some(bundle) => c.arg("-b").arg(bundle),
            None => c.arg("-a").arg(&editor.name),
        };
        if !terminal {
            c.arg(path);
        }
        c
    } else {
        let cli = editor.cli.clone().unwrap_or_else(|| editor.id.clone());
        let mut c = crate::util::command(if cfg!(windows) {
            format!("{cli}.cmd")
        } else {
            cli
        });
        c.arg(path);
        c
    };
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(tr!(
            "{0} n'a pas pu ouvrir {1}",
            editor.name,
            path.display()
        )))
    }
}

/// How an editor is asked for a file at a line.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FileCall {
    Command {
        program: PathBuf,
        args: Vec<OsString>,
    },
    /// `cursor://file/<path>:<line>`.
    Link(String),
}

/// Opens `file` at `line` in `editor`, in the window of `folder` (its project, or the task's
/// copy), which opens when it was not. The line follows the text ([`line_of`]).
pub fn open_file(
    editor: &Editor,
    folder: Option<&Path>,
    file: &Path,
    line: Option<u64>,
) -> io::Result<()> {
    let call = file_call(editor, folder, file, line).ok_or_else(|| {
        io::Error::other(tr!(
            "{0} ne peut pas ouvrir un fichier à une ligne.",
            editor.name
        ))
    })?;
    let (program, args) = match call {
        FileCall::Link(link) => return open_link(&link),
        FileCall::Command { program, args } => (program, args),
    };
    let status = crate::util::command(program)
        .args(args)
        // Set when Mirador was started from an editor's terminal: the command would talk to
        // that window alone.
        .env_remove("VSCODE_IPC_HOOK_CLI")
        .env_remove("ELECTRON_RUN_AS_NODE")
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(tr!(
            "{0} n'a pas pu ouvrir {1}",
            editor.name,
            file.display()
        )))
    }
}

/// The command of the VS Code family is the one inside its app: it needs neither `PATH` nor
/// the confirmation its links ask for. `None` for a terminal.
fn file_call(
    editor: &Editor,
    folder: Option<&Path>,
    file: &Path,
    line: Option<u64>,
) -> Option<FileCall> {
    let at_line = || {
        let mut text = file.as_os_str().to_os_string();
        if let Some(line) = line {
            text.push(format!(":{line}"));
        }
        text
    };
    let folder = folder.map(|f| f.as_os_str().to_os_string());
    match editor.family {
        Family::VsCode => {
            let args = folder
                .into_iter()
                .chain(["--goto".into(), at_line()])
                .collect();
            if !cfg!(target_os = "macos") {
                let cli = editor.cli.clone().unwrap_or_else(|| editor.id.clone());
                let program = if cfg!(windows) {
                    format!("{cli}.cmd")
                } else {
                    cli
                };
                return Some(FileCall::Command {
                    program: program.into(),
                    args,
                });
            }
            let inside = editor.app_path.as_ref().and_then(|app| {
                let cli = editor.cli.as_deref()?;
                Some(app.join("Contents/Resources/app/bin").join(cli)).filter(|p| p.is_file())
            });
            if let Some(program) = inside {
                return Some(FileCall::Command { program, args });
            }
            let mut link = url::Url::from_file_path(file).ok()?.to_string();
            link.replace_range(..FILE_SCHEME.len(), "");
            if let Some(line) = line {
                link.push_str(&format!(":{line}"));
            }
            let scheme = editor.url_scheme.as_deref()?;
            Some(FileCall::Link(format!("{scheme}://file{link}")))
        }
        // The IDE already running takes the call over.
        Family::JetBrains if cfg!(target_os = "macos") => {
            let mut args: Vec<OsString> = ["-n", "-b", editor.bundle_id()?, "--args"]
                .map(OsString::from)
                .to_vec();
            args.extend(folder);
            if let Some(line) = line {
                args.extend(["--line".into(), line.to_string().into()]);
            }
            args.push(file.as_os_str().to_os_string());
            Some(FileCall::Command {
                program: "open".into(),
                args,
            })
        }
        Family::JetBrains | Family::Terminal => None,
    }
}

const FILE_SCHEME: &str = "file://";
/// Past this, the line is trusted as given.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// The line `text` is on in `file` now: `line` when it still is, else the nearest one that
/// reads the same (the file went on changing since the diff), else `line`.
pub fn line_of(file: &Path, line: Option<u64>, text: Option<&str>) -> Option<u64> {
    let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
        return line;
    };
    let small = std::fs::metadata(file).is_ok_and(|m| m.len() <= MAX_FILE_BYTES);
    let Some(content) = small
        .then(|| std::fs::read(file).ok())
        .flatten()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    else {
        return line;
    };
    let same = (1u64..)
        .zip(content.lines())
        .filter(|(_, l)| *l == text)
        .map(|(number, _)| number);
    match line {
        Some(line) => same.min_by_key(|n| n.abs_diff(line)).or(Some(line)),
        None => {
            // Without a number, only a line found once is that one.
            let mut same = same;
            same.next().filter(|_| same.next().is_none())
        }
    }
}

/// Longest prompt the extension accepts in a link (read in its code, version 2.1.333).
pub const MAX_PROMPT_CHARS: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    #[error(
        "{}",
        tr!("La demande dépasse {0} caractères : l'extension la refuserait.", MAX_PROMPT_CHARS)
    )]
    TooLong,
    #[error(
        "{}",
        tr!("La demande contient des caractères de contrôle : l'extension la refuserait.")
    )]
    ControlCharacters,
    #[error("{}", tr!("La demande est vide."))]
    Empty,
    #[error(
        "{}",
        tr!("{0} n'a pas l'extension Claude Code : la demande ne peut pas y être pré-remplie.", .0)
    )]
    NoExtension(String),
}

/// The extension's link: `cursor://anthropic.claude-code/open?prompt=…` fills the message box
/// without sending it; `session=<id>` brings that conversation back. The link goes to the window
/// in front: put the right one in front first.
pub fn extension_link(
    editor: &Editor,
    prompt: Option<&str>,
    session: Option<&str>,
) -> Result<String, LinkError> {
    let scheme = editor
        .url_scheme
        .as_deref()
        .ok_or_else(|| LinkError::NoExtension(editor.name.clone()))?;
    let mut url = url::Url::parse(&format!("{scheme}://anthropic.claude-code/open"))
        .expect("static link is valid");
    {
        let mut query = url.query_pairs_mut();
        if let Some(prompt) = prompt {
            let prompt = prompt.trim();
            if prompt.is_empty() {
                return Err(LinkError::Empty);
            }
            if prompt.chars().count() > MAX_PROMPT_CHARS {
                return Err(LinkError::TooLong);
            }
            if prompt
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
            {
                return Err(LinkError::ControlCharacters);
            }
            query.append_pair("prompt", prompt);
        }
        if let Some(session) = session {
            query.append_pair("session", session);
        }
    }
    // The extension reads %20, not '+', as a space.
    Ok(url.as_str().replace('+', "%20"))
}

/// Hands a link to the system (`open` on macOS, `xdg-open` on Linux, the shell's own call on
/// Windows: a command line would cut it at its first `&`).
pub fn open_link(link: &str) -> io::Result<()> {
    if hand_over(link)? {
        Ok(())
    } else {
        Err(io::Error::other(tr!(
            "le lien n'a pas pu être ouvert : {0}",
            link
        )))
    }
}

#[cfg(not(windows))]
fn hand_over(link: &str) -> io::Result<bool> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    Ok(crate::util::command(program).arg(link).status()?.success())
}

#[cfg(windows)]
fn hand_over(link: &str) -> io::Result<bool> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (open, link) = (wide("open"), wide(link));
    // SAFETY: both strings end with a zero and outlive the call; the others may be null.
    let answer = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            open.as_ptr(),
            link.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Above 32: done; the rest are errors.
    Ok(answer as isize > 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(id: &str) -> Editor {
        crate::editors::known(id).unwrap()
    }

    #[test]
    fn builds_the_extension_link() {
        assert_eq!(
            extension_link(&editor("cursor"), Some("Corrige le bug & teste"), None).unwrap(),
            "cursor://anthropic.claude-code/open?prompt=Corrige%20le%20bug%20%26%20teste"
        );
        assert_eq!(
            extension_link(&editor("vscode"), None, Some("0a1b")).unwrap(),
            "vscode://anthropic.claude-code/open?session=0a1b"
        );
    }

    #[cfg(target_os = "macos")]
    fn args(call: Option<FileCall>) -> (PathBuf, Vec<String>) {
        let Some(FileCall::Command { program, args }) = call else {
            panic!("{call:?}")
        };
        let args = args.into_iter().map(|a| a.into_string().unwrap());
        (program, args.collect())
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_file_opens_at_its_line_in_its_project() {
        let app = tempfile::tempdir().unwrap();
        let bin = app.path().join("Contents/Resources/app/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("cursor"), "").unwrap();
        let mut cursor = editor("cursor");
        cursor.app_path = Some(app.path().into());
        let (folder, file) = (Path::new("/w/my app"), Path::new("/w/my app/src/été.rs"));
        assert_eq!(
            args(file_call(&cursor, Some(folder), file, Some(12))),
            (
                bin.join("cursor"),
                vec![
                    "/w/my app".into(),
                    "--goto".into(),
                    "/w/my app/src/été.rs:12".into()
                ]
            )
        );
        // Without its command: the link.
        assert_eq!(
            file_call(&editor("vscode"), Some(folder), file, Some(12)),
            Some(FileCall::Link(
                "vscode://file/w/my%20app/src/%C3%A9t%C3%A9.rs:12".into()
            ))
        );
        assert_eq!(
            args(file_call(
                &editor("jetbrains"),
                Some(folder),
                file,
                Some(12)
            ))
            .1,
            [
                "-n",
                "-b",
                "com.jetbrains.intellij",
                "--args",
                "/w/my app",
                "--line",
                "12",
                "/w/my app/src/été.rs"
            ]
        );
        assert_eq!(file_call(&editor("iterm"), None, file, None), None);
    }

    #[test]
    fn the_line_follows_its_text() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.rs");
        std::fs::write(&file, "one\ntwo\n}\nthree\n}\n").unwrap();
        // Still there, moved, gone, the nearest of two.
        assert_eq!(line_of(&file, Some(2), Some("two")), Some(2));
        assert_eq!(line_of(&file, Some(9), Some("three")), Some(4));
        assert_eq!(line_of(&file, Some(3), Some("four")), Some(3));
        assert_eq!(line_of(&file, Some(6), Some("}")), Some(5));
        // Without a number: found once, or not at all.
        assert_eq!(line_of(&file, None, Some("one")), Some(1));
        assert_eq!(line_of(&file, None, Some("}")), None);
        assert_eq!(line_of(&file, Some(3), None), Some(3));
        assert_eq!(
            line_of(&folder.path().join("gone"), Some(3), Some("a")),
            Some(3)
        );
    }

    #[test]
    fn refuses_what_the_extension_would_refuse() {
        let long = "a".repeat(MAX_PROMPT_CHARS + 1);
        assert_eq!(
            extension_link(&editor("cursor"), Some(&long), None),
            Err(LinkError::TooLong)
        );
        assert_eq!(
            extension_link(&editor("cursor"), Some("a\u{7}b"), None),
            Err(LinkError::ControlCharacters)
        );
        assert_eq!(
            extension_link(&editor("cursor"), Some("  "), None),
            Err(LinkError::Empty)
        );
        assert!(extension_link(&editor("cursor"), Some("ligne 1\nligne 2"), None).is_ok());
        assert_eq!(
            extension_link(&editor("kiro"), None, Some("0a1b")).unwrap(),
            "kiro://anthropic.claude-code/open?session=0a1b"
        );
        assert!(matches!(
            extension_link(&editor("iterm"), Some("a"), None),
            Err(LinkError::NoExtension(_))
        ));
    }
}
