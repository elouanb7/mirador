//! Where this install keeps `mirador-hook`, the binary « Connecter Claude Code » writes into
//! `~/.claude/settings.json`. Tauri ships it beside the app's executable (`externalBin`).

use std::path::{Path, PathBuf};

fn file_name() -> &'static str {
    if cfg!(windows) {
        "mirador-hook.exe"
    } else {
        "mirador-hook"
    }
}

/// The hook beside the executable; inside an AppImage, a copy in Mirador's data folder, because
/// the image is mounted at a new temporary path on every launch and Claude Code's settings must
/// point at a file that stays. `None` when the install has no hook.
pub fn hook_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let beside = exe.parent()?.join(file_name());
    if !beside.is_file() {
        return None;
    }
    if std::env::var_os("APPIMAGE").is_some() {
        let stable = mirador_core::paths::data_dir()
            .join("bin")
            .join(file_name());
        return copy_if_changed(&beside, &stable).ok().map(|()| stable);
    }
    Some(beside)
}

fn copy_if_changed(from: &Path, to: &Path) -> std::io::Result<()> {
    let same = match (std::fs::read(from), std::fs::read(to)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        return Ok(());
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Write beside, then rename: a hook Claude Code runs at this moment never reads half a file.
    let partial = to.with_extension("partial");
    std::fs::copy(from, &partial)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&partial, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_only_when_the_hook_changed() {
        let dir = std::env::temp_dir().join(format!("mirador-hook-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("source");
        let to = dir.join("bin").join("mirador-hook");
        std::fs::write(&from, b"v1").unwrap();
        copy_if_changed(&from, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"v1");
        std::fs::write(&from, b"v2").unwrap();
        copy_if_changed(&from, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"v2");
        assert!(!to.with_extension("partial").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
