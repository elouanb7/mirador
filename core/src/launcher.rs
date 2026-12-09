//! Opens a workspace in the editor (cahier des charges, « Ouvrir le bon workspace »).
//!
//! On macOS `open -a Cursor <path>` opens the window if it does not exist and brings it back
//! otherwise. Elsewhere the editor's command line does the same. Putting a precise window in
//! front (Accessibility, `SetForegroundWindow`, X11) comes with the command bar step.

use std::io;
use std::path::Path;
use std::process::Command;

pub use crate::editors::Editor;

/// Opens a folder or a `.code-workspace`, reusing its window when it is already open. A terminal
/// is only brought back.
pub fn open_workspace(editor: &Editor, path: &Path) -> io::Result<()> {
    let terminal = editor.family == crate::editors::Family::Terminal;
    let mut command = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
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
        let mut c = Command::new(if cfg!(windows) {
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

/// Hands a link to the system (`open` on macOS, `xdg-open` on Linux, `start` on Windows).
pub fn open_link(link: &str) -> io::Result<()> {
    let status = if cfg!(target_os = "macos") {
        Command::new("open").arg(link).status()?
    } else if cfg!(windows) {
        Command::new("cmd")
            .args(["/C", "start", "", link])
            .status()?
    } else {
        Command::new("xdg-open").arg(link).status()?
    };
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(tr!(
            "le lien n'a pas pu être ouvert : {0}",
            link
        )))
    }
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
