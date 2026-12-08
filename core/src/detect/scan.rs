//! The code folders chosen in the settings: git repositories and `.code-workspace` files.

use super::{Sighting, SightingKind};
use std::path::{Path, PathBuf};

/// How deep below a root to look (`~/Code/Client/project` is depth 2).
const MAX_DEPTH: usize = 3;

const SKIPPED: &[&str] = &[
    "node_modules",
    "target",
    "vendor",
    "build",
    "dist",
    "Pods",
    "DerivedData",
    "venv",
    "__pycache__",
];

pub fn sightings(roots: &[impl AsRef<Path>]) -> Vec<Sighting> {
    let mut out = Vec::new();
    for root in roots {
        walk(root.as_ref(), MAX_DEPTH, &mut out);
    }
    out
}

/// The git repositories inside a folder, at most `depth` levels down.
pub fn repositories(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(dir, depth, &mut out);
    out.into_iter()
        .filter(|s| s.kind == SightingKind::Folder)
        .map(|s| s.path)
        .collect()
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Sighting>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || SKIPPED.contains(&name.as_str()) {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_file() && name.ends_with(".code-workspace") {
            out.push(sighting(&path, SightingKind::CodeWorkspace));
        } else if file_type.is_dir() {
            let git = path.join(".git");
            if is_git_worktree(&git) {
                continue;
            }
            if git.exists() {
                out.push(sighting(&path, SightingKind::Folder));
            } else if depth > 1 {
                walk(&path, depth - 1, out);
            }
        }
    }
}

/// A git worktree is a copy of another repository: its `.git` is a file that points into
/// `<repository>/.git/worktrees/<name>`. (A submodule's points into `.git/modules`.)
fn is_git_worktree(git: &Path) -> bool {
    git.is_file()
        && std::fs::read_to_string(git).is_ok_and(|text| {
            text.lines()
                .filter_map(|line| line.strip_prefix("gitdir:"))
                .any(|dir| {
                    Path::new(dir.trim())
                        .parent()
                        .and_then(Path::file_name)
                        .is_some_and(|name| name == "worktrees")
                })
        })
}

fn sighting(path: &Path, kind: SightingKind) -> Sighting {
    Sighting {
        path: path.to_path_buf(),
        kind,
        source: "scan".to_string(),
        seen_at: None,
        editor_rank: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_repos_and_workspace_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("client/app/.git")).unwrap();
        fs::create_dir_all(root.join("client/app/sub/.git")).unwrap();
        fs::create_dir_all(root.join("node_modules/x/.git")).unwrap();
        fs::create_dir_all(root.join("a/b/c/d/.git")).unwrap();
        fs::write(root.join("client/all.code-workspace"), "{}").unwrap();
        fs::create_dir_all(root.join("client/app-feature")).unwrap();
        fs::write(
            root.join("client/app-feature/.git"),
            "gitdir: ../app/.git/worktrees/app-feature\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("client/module")).unwrap();
        fs::write(
            root.join("client/module/.git"),
            "gitdir: ../.git/modules/module\n",
        )
        .unwrap();

        let mut found: Vec<String> = sightings(&[root])
            .iter()
            .map(|s| {
                s.path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        found.sort();
        assert_eq!(
            found,
            vec!["client/all.code-workspace", "client/app", "client/module"]
        );
        assert_eq!(repositories(root, 1), Vec::<PathBuf>::new());
        let mut repos = repositories(&root.join("client"), 1);
        repos.sort();
        assert_eq!(
            repos,
            vec![root.join("client/app"), root.join("client/module")]
        );
    }
}
