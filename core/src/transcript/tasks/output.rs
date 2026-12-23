//! Where Claude Code writes what a background command prints:
//! `<temporary folder>/claude-<uid>/<project>/<session>/tasks/<id>.output` (`claude` without the
//! number on Windows), `<project>` and `<session>` being the transcript's own folder and name.
//! The temporary folder is `$CLAUDE_CODE_TMPDIR`, else `/tmp` on macOS and the system's on Linux
//! and Windows (Claude Code's documentation of that variable).
//!
//! The path is made from the transcript's place. The one Claude Code recorded only says which
//! temporary folder it had, when it is not Mirador's: a transcript is text an agent had a hand
//! in, it cannot have Mirador open a file elsewhere. A link on the way is refused too.

use std::fs::File;
use std::path::{Path, PathBuf};

/// `b1x2y3z4w`: nothing that can leave a folder.
pub(super) fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The output of the task `id`; `None` when there is none, or not where it belongs.
pub(super) fn open(transcript: &Path, id: &str, recorded: Option<&Path>) -> Option<File> {
    let inside = inside(transcript, id)?;
    let recorded = recorded.and_then(|path| root_of(path, &inside));
    recorded
        .into_iter()
        .chain(roots())
        .find_map(|root| open_in(&root, &inside))
}

/// `<project>/<session>/tasks/<id>.output`.
fn inside(transcript: &Path, id: &str) -> Option<PathBuf> {
    if !is_id(id) {
        return None;
    }
    let project = transcript.parent()?.file_name()?;
    let session = transcript.file_stem()?;
    Some(
        Path::new(project)
            .join(session)
            .join("tasks")
            .join(format!("{id}.output")),
    )
}

/// `claude-501`, or `claude` on Windows.
fn folder_name() -> String {
    #[cfg(unix)]
    {
        // SAFETY: getuid(2) only returns a number.
        format!("claude-{}", unsafe { libc::getuid() })
    }
    #[cfg(not(unix))]
    {
        "claude".to_string()
    }
}

/// The folders Claude Code may have used, as far as Mirador's own environment tells.
fn roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = std::env::var_os("CLAUDE_CODE_TMPDIR")
        .into_iter()
        .map(PathBuf::from)
        .collect();
    if cfg!(unix) {
        roots.push(PathBuf::from("/tmp"));
    }
    roots.push(std::env::temp_dir());
    let name = folder_name();
    roots.into_iter().map(|root| root.join(&name)).collect()
}

/// The `claude-<uid>` folder of a recorded path, when the rest of it is what it should be.
fn root_of(recorded: &Path, inside: &Path) -> Option<PathBuf> {
    if !recorded.is_absolute() || !recorded.ends_with(inside) {
        return None;
    }
    let root = recorded.ancestors().nth(inside.components().count())?;
    (root.file_name()? == folder_name().as_str()).then(|| root.to_path_buf())
}

fn open_in(root: &Path, inside: &Path) -> Option<File> {
    let root = crate::paths::canonical(root).ok()?;
    let path = root.join(inside);
    // The same once its links are followed: there is none past the root.
    if crate::paths::canonical(&path).ok()? != path {
        return None;
    }
    if !std::fs::symlink_metadata(&path).ok()?.is_file() || !is_ours(&root) {
        return None;
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Not even one put there in between.
        options.custom_flags(libc::O_NOFOLLOW);
    }
    options.open(&path).ok()
}

/// The temporary folder is shared between users: only the user's own is read.
fn is_ours(root: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: getuid(2) only returns a number.
        std::fs::metadata(root).is_ok_and(|m| m.uid() == unsafe { libc::getuid() })
    }
    #[cfg(not(unix))]
    {
        root.is_dir()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    const ID: &str = "b1x2y3z4w";

    /// A temporary folder and a transcript elsewhere, as Claude Code lays them out.
    fn layout() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let transcript = dir.path().join("projects/-w-app/s1.jsonl");
        let output = dir
            .path()
            .join("tmp")
            .join(folder_name())
            .join("-w-app/s1/tasks")
            .join(format!("{ID}.output"));
        std::fs::create_dir_all(output.parent().unwrap()).unwrap();
        std::fs::write(&output, "done\n").unwrap();
        (dir, transcript, output)
    }

    fn text(file: Option<File>) -> Option<String> {
        let mut text = String::new();
        file?.read_to_string(&mut text).ok()?;
        Some(text)
    }

    #[test]
    fn opens_the_output_recorded_where_it_belongs() {
        let (_dir, transcript, output) = layout();
        assert_eq!(
            text(open(&transcript, ID, Some(&output))).as_deref(),
            Some("done\n")
        );
        // Without a recorded path, Mirador's own temporary folders do not have it.
        assert!(open(&transcript, ID, None).is_none());
        assert!(open(&transcript, "b9", Some(&output)).is_none());
    }

    #[test]
    fn a_recorded_path_that_points_elsewhere_is_not_opened() {
        let (dir, transcript, output) = layout();
        let secret = dir.path().join("secret.txt");
        std::fs::write(&secret, "secret").unwrap();
        let elsewhere = dir.path().join("other/-w-app/s1/tasks");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let elsewhere = elsewhere.join(format!("{ID}.output"));
        std::fs::write(&elsewhere, "secret").unwrap();
        let tasks = output.parent().unwrap();
        for path in [
            secret.clone(),
            elsewhere,
            tasks.join("../../../../../../secret.txt"),
            PathBuf::from("-w-app/s1/tasks/b1x2y3z4w.output"),
        ] {
            assert!(open(&transcript, ID, Some(&path)).is_none(), "{path:?}");
        }
        for id in ["../../secret", "", "a/b", "..", "a.b"] {
            assert!(open(&transcript, id, Some(&output)).is_none(), "{id}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_on_the_way_is_not_followed() {
        let (dir, transcript, output) = layout();
        let secret = dir.path().join("secret.txt");
        std::fs::write(&secret, "secret").unwrap();
        std::fs::remove_file(&output).unwrap();
        std::os::unix::fs::symlink(&secret, &output).unwrap();
        assert!(open(&transcript, ID, Some(&output)).is_none());
        // Nor a folder that is one.
        let tasks = output.parent().unwrap();
        std::fs::remove_dir_all(tasks).unwrap();
        let other = dir.path().join("elsewhere");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join(format!("{ID}.output")), "secret").unwrap();
        std::os::unix::fs::symlink(&other, tasks).unwrap();
        assert!(open(&transcript, ID, Some(&output)).is_none());
    }
}
