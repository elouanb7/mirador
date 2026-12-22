//! Where Mirador keeps its data and listens. No user path is written in the code: everything
//! derives from the system's standard folders, and two variables override them (tests, dev).

use std::path::{Path, PathBuf};

/// Overrides the data folder (SQLite base, and the socket on macOS).
pub const ENV_DATA_DIR: &str = "MIRADOR_DATA_DIR";
/// Overrides the socket: a file path on macOS and Linux, a pipe name on Windows.
pub const ENV_SOCKET: &str = "MIRADOR_SOCKET";
/// Overrides the folder of the isolated copies (tests).
pub const ENV_COPIES_DIR: &str = "MIRADOR_COPIES_DIR";
/// Overrides the folder of the hosted sessions' keepers (tests).
pub const ENV_KEPT_DIR: &str = "MIRADOR_KEPT_DIR";

/// `~/Library/Application Support/Mirador` on macOS, `%APPDATA%\Mirador` on Windows,
/// `~/.local/share/mirador` on Linux.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(ENV_DATA_DIR) {
        return PathBuf::from(dir);
    }
    let base = dirs::data_dir().unwrap_or_else(std::env::temp_dir);
    if cfg!(target_os = "linux") {
        base.join("mirador")
    } else {
        base.join("Mirador")
    }
}

/// Where the isolated copies go (`isolation`): `~/.mirador/copies`, the same for every Mirador
/// on the machine. Not in the data folder, whose path has a space on macOS (`Application
/// Support`): many build tools stumble on it.
pub fn copies_dir() -> PathBuf {
    std::env::var_os(ENV_COPIES_DIR)
        .map_or_else(|| home().join(".mirador").join("copies"), PathBuf::from)
}

/// Where each hosted session's keeper (`hosted::keeper`) leaves its socket and its file:
/// `~/.mirador/kept`, the same for every Mirador on the machine (Mirador Dev takes up the
/// released app's sessions, and the other way round). Short on purpose: a socket's path must
/// fit in 104 bytes on macOS, which the data folder (`Application Support`) would come close to.
pub fn kept_dir() -> PathBuf {
    std::env::var_os(ENV_KEPT_DIR)
        .map_or_else(|| home().join(".mirador").join("kept"), PathBuf::from)
}

/// `path` with its links followed, as `std::fs::canonicalize`, spelled as Windows shows it: `C:\…`
/// and not `\\?\C:\…`, which git and the editors refuse. Always this one in the core: two spellings
/// of a folder never match.
pub fn canonical(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    Ok(real
        .to_str()
        .and_then(without_verbatim_prefix)
        .map_or(real, PathBuf::from))
}

/// `\\?\C:\a` → `C:\a`, `\\?\UNC\server\share` → `\\server\share`; `None` for any other path.
fn without_verbatim_prefix(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\")?;
    if let Some(share) = rest.strip_prefix(r"UNC\") {
        return Some(format!(r"\\{share}"));
    }
    let mut start = rest.chars();
    let drive = start.next()?.is_ascii_alphabetic() && start.next()? == ':';
    drive.then(|| rest.to_string())
}

pub fn db_path() -> PathBuf {
    data_dir().join("mirador.db")
}

/// The socket address: `<data dir>/mirador.sock` on macOS, `$XDG_RUNTIME_DIR/mirador.sock` on
/// Linux, the pipe `\\.\pipe\mirador` on Windows.
pub fn socket_address() -> String {
    if let Some(addr) = std::env::var_os(ENV_SOCKET) {
        return addr.to_string_lossy().into_owned();
    }
    if cfg!(windows) {
        return "mirador".to_string();
    }
    let dir = if cfg!(target_os = "linux") {
        std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(data_dir)
    } else {
        data_dir()
    };
    dir.join("mirador.sock").to_string_lossy().into_owned()
}

/// `~/.claude`, or `$CLAUDE_CONFIG_DIR` when Claude Code is configured to live elsewhere.
pub fn claude_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    home().join(".claude")
}

/// `~/.claude.json` (Claude Code's own state, including the folders it ran in).
pub fn claude_json() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        return PathBuf::from(dir).join(".claude.json");
    }
    home().join(".claude.json")
}

/// The user's settings file, where "Brancher Claude Code" installs the hooks.
pub fn claude_user_settings() -> PathBuf {
    claude_home().join("settings.json")
}

/// The user's own instructions to Claude Code, `~/.claude/CLAUDE.md`: where « Suivi des tâches
/// dans STATUS.md » adds its rule (`claude_rules`).
pub fn claude_user_memory() -> PathBuf {
    claude_home().join("CLAUDE.md")
}

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_path_reads_as_windows_shows_it() {
        let plain = |path| without_verbatim_prefix(path);
        assert_eq!(plain(r"\\?\C:\code\app").as_deref(), Some(r"C:\code\app"));
        assert_eq!(plain(r"\\?\d:\").as_deref(), Some(r"d:\"));
        assert_eq!(plain(r"\\?\UNC\nas\code").as_deref(), Some(r"\\nas\code"));
        for kept in ["/w/a", r"C:\code", r"\\nas\code", r"\\?\Volume{4c1b}\code"] {
            assert_eq!(plain(kept), None, "{kept}");
        }
    }

    #[test]
    fn a_folder_has_one_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let real = canonical(dir.path()).unwrap();
        assert!(!real.to_string_lossy().starts_with(r"\\?\"), "{real:?}");
        assert_eq!(canonical(&real).unwrap(), real);
        assert!(canonical(real.join("absent")).is_err());
    }
}
