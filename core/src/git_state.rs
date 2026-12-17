//! « Non publié » : the work a repository holds that never reached its remote. Files not
//! committed, in the repository and in each of its worktrees, and branches with commits that no
//! remote has.
//!
//! Only reads, through the user's own `git`: no fetch, no network. `GIT_OPTIONAL_LOCKS=0` keeps
//! `git status` from taking the index lock, so an agent's commit never fails because Mirador was
//! looking; `core.fsmonitor=false` keeps a repository's configuration from starting a program.

use crate::util::mtime_ms;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// A repository that takes longer is left out of this round.
const GIT_TIMEOUT: Duration = Duration::from_secs(5);
/// Changed files whose date is looked at, to say when the work was last touched.
const MAX_DATED_FILES: usize = 200;
/// The most recent branches whose commits are counted.
const MAX_BRANCHES: usize = 30;
/// Repositories read at the same time.
const MAX_READERS: usize = 6;

/// The files not committed in one checkout: the repository itself, or one of its worktrees.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckoutState {
    pub folder: PathBuf,
    /// `None`: no branch (detached).
    pub branch: Option<String>,
    /// A worktree, not the repository's own folder.
    pub is_worktree: bool,
    /// Tracked files changed, added, removed or in conflict.
    pub changed: usize,
    /// Files or folders git does not follow yet.
    pub untracked: usize,
    /// When the newest of these files was written (milliseconds).
    pub last_change_at: Option<i64>,
}

impl CheckoutState {
    pub fn is_clean(&self) -> bool {
        self.changed == 0 && self.untracked == 0
    }
}

/// A branch with commits no remote has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpushedBranch {
    pub name: String,
    pub commits: usize,
    /// It has no branch of its own on the remote yet.
    pub never_pushed: bool,
    /// Milliseconds.
    pub last_commit_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepositoryState {
    /// The repository's own folder, even when it was read from a folder inside it.
    pub root: PathBuf,
    /// The checkouts with files not committed.
    pub checkouts: Vec<CheckoutState>,
    /// The most recent first; always empty for a repository without a remote.
    pub unpushed: Vec<UnpushedBranch>,
}

impl RepositoryState {
    pub fn is_clean(&self) -> bool {
        self.checkouts.is_empty() && self.unpushed.is_empty()
    }

    /// When the work left there was last touched (milliseconds).
    pub fn last_touched_at(&self) -> Option<i64> {
        let files = self.checkouts.iter().filter_map(|c| c.last_change_at);
        let commits = self.unpushed.iter().filter_map(|b| b.last_commit_at);
        files.chain(commits).max()
    }
}

/// What is left hanging in the repository at `root`; `None` when git does not answer there.
pub fn read(root: &Path) -> Option<RepositoryState> {
    let listed = parse_worktrees(&git(root, &["worktree", "list", "--porcelain"])?);
    let repository = listed
        .iter()
        .find(|(_, is_worktree)| !is_worktree)
        .map_or_else(|| root.to_path_buf(), |(folder, _)| folder.clone());
    let checkouts = listed
        .into_iter()
        .filter_map(|(folder, is_worktree)| {
            let status = git(
                &folder,
                &[
                    "status",
                    "--porcelain=v2",
                    "--branch",
                    "-z",
                    "--untracked-files=normal",
                ],
            )?;
            let (mut state, paths) = parse_status(&status);
            state.last_change_at = paths
                .iter()
                .take(MAX_DATED_FILES)
                .filter_map(|path| mtime_ms(&folder.join(path)))
                .max();
            state.folder = folder;
            state.is_worktree = is_worktree;
            Some(state)
        })
        .filter(|state| !state.is_clean())
        .collect();
    Some(RepositoryState {
        root: repository,
        checkouts,
        unpushed: unpushed_branches(root),
    })
}

/// Whether `git` can run. On a Mac without Apple's developer tools, `/usr/bin/git` is there but
/// only opens the dialog that installs them: `xcode-select` tells, without a dialog.
pub fn is_available() -> bool {
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("/usr/bin/xcode-select");
        command.arg("-p");
        command
    } else {
        let mut command = Command::new("git");
        command.arg("--version");
        command
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// [`read`] for each of `folders`, a few at a time, in their order: each answer is mostly a wait
/// for git.
pub fn read_all(folders: &[PathBuf]) -> Vec<Option<RepositoryState>> {
    let next = AtomicUsize::new(0);
    let states: Vec<Mutex<Option<RepositoryState>>> =
        folders.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..folders.len().min(MAX_READERS) {
            scope.spawn(|| {
                while let Some((folder, state)) = {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    folders.get(index).zip(states.get(index))
                } {
                    *state.lock().unwrap_or_else(|e| e.into_inner()) = read(folder);
                }
            });
        }
    });
    states
        .into_iter()
        .map(|state| state.into_inner().unwrap_or_else(|e| e.into_inner()))
        .collect()
}

fn unpushed_branches(root: &Path) -> Vec<UnpushedBranch> {
    if git(root, &["remote"]).is_none_or(|remotes| remotes.trim().is_empty()) {
        return Vec::new();
    }
    let Some(refs) = git(
        root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:short)%09%(upstream:short)%09%(upstream:track,nobracket)%09%(committerdate:unix)",
            "refs/heads",
        ],
    ) else {
        return Vec::new();
    };
    parse_branches(&refs)
        .into_iter()
        .take(MAX_BRANCHES)
        .filter_map(|mut branch| {
            let reference = format!("refs/heads/{}", branch.name);
            branch.commits = git(
                root,
                &["rev-list", "--count", &reference, "--not", "--remotes"],
            )?
            .trim()
            .parse()
            .ok()?;
            (branch.commits > 0).then_some(branch)
        })
        .collect()
}

/// The folders of `git worktree list --porcelain`, and whether each is a worktree: git gives the
/// repository itself first. One whose folder is gone, or without files (bare), is left out.
fn parse_worktrees(text: &str) -> Vec<(PathBuf, bool)> {
    text.split("\n\n")
        .filter(|block| !block.trim().is_empty())
        .enumerate()
        .filter_map(|(index, block)| {
            let folder = block.lines().find_map(|l| l.strip_prefix("worktree "))?;
            let unusable = block
                .lines()
                .any(|l| l == "bare" || l == "prunable" || l.starts_with("prunable "));
            (!unusable).then(|| (PathBuf::from(folder), index > 0))
        })
        .collect()
}

/// `git status --porcelain=v2 --branch -z`: the counts, and the paths that changed.
fn parse_status(text: &str) -> (CheckoutState, Vec<&str>) {
    let mut state = CheckoutState::default();
    let mut paths = Vec::new();
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        if let Some(head) = entry.strip_prefix("# branch.head ") {
            state.branch = (head != "(detached)").then(|| head.to_string());
            continue;
        }
        // The path comes after a fixed number of fields, and may hold spaces.
        let fields = match entry.as_bytes().first() {
            Some(b'?') => 2,
            Some(b'1') => 9,
            Some(b'2') => 10,
            Some(b'u') => 11,
            _ => continue,
        };
        if fields == 2 {
            state.untracked += 1;
        } else {
            state.changed += 1;
        }
        if fields == 10 {
            // A renamed file: its old path follows, on its own.
            entries.next();
        }
        paths.extend(entry.splitn(fields, ' ').nth(fields - 1));
    }
    (state, paths)
}

/// The branches that may hold commits of their own. One whose remote branch was deleted is left
/// out: that is what a merged pull request leaves, and a squashed one keeps its old commits.
fn parse_branches(text: &str) -> Vec<UnpushedBranch> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let name = fields.next().filter(|name| !name.is_empty())?;
            let upstream = fields.next()?;
            let track = fields.next()?;
            let seconds = fields.next().and_then(|s| s.parse::<i64>().ok());
            (track != "gone").then(|| UnpushedBranch {
                name: name.to_string(),
                commits: 0,
                // `git worktree add -b x origin/main` follows `main`, not a branch of its own.
                never_pushed: upstream
                    .split_once('/')
                    .is_none_or(|(_, remote_branch)| remote_branch != name),
                last_commit_at: seconds.map(|s| s * 1000),
            })
        })
        .collect()
}

/// The GitHub repository (`owner/name`, in lower case) of the folder's `origin`, else of its
/// first remote there.
pub fn github_repository(folder: &Path) -> Option<String> {
    let remotes = git(folder, &["remote", "-v"])?;
    let mut found: Vec<(&str, String)> = remotes
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once('\t')?;
            let address = rest.rsplit_once(' ').map_or(rest, |(address, _)| address);
            Some((name, crate::pull_requests::repository_of_remote(address)?))
        })
        .collect();
    // Stable: the others keep git's order.
    found.sort_by_key(|(name, _)| *name != "origin");
    found.into_iter().next().map(|(_, repository)| repository)
}

/// What `git` prints in `folder`; `None` when it fails, is missing, or takes too long.
fn git(folder: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .args(args)
        .current_dir(folder)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    output_within(command, GIT_TIMEOUT)
}

/// What `command` prints; `None` when it fails, is missing, or takes longer than `timeout` (it
/// is stopped).
pub(crate) fn output_within(mut command: Command, timeout: Duration) -> Option<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // Read aside: a long answer would fill the pipe and the program would never end.
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).ok().map(|_| bytes)
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let bytes = reader.join().ok()??;
    status
        .success()
        .then(|| String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_the_files_not_committed() {
        let text = "# branch.oid abc\0# branch.head chat tabs\0\
            1 .M N... 100644 100644 100644 a1 a2 src/my file.rs\0\
            2 R. N... 100644 100644 100644 a1 a2 R100 new.rs\0old.rs\0\
            u UU N... 100644 100644 100644 100644 a1 a2 a3 both.rs\0\
            ? notes/\0";
        let (state, paths) = parse_status(text);
        assert_eq!(state.branch.as_deref(), Some("chat tabs"));
        assert_eq!((state.changed, state.untracked), (3, 1));
        assert_eq!(paths, ["src/my file.rs", "new.rs", "both.rs", "notes/"]);
    }

    #[test]
    fn a_clean_detached_checkout_has_no_branch() {
        let (state, paths) = parse_status("# branch.oid abc\0# branch.head (detached)\0");
        assert!(state.is_clean() && paths.is_empty());
        assert_eq!(state.branch, None);
    }

    #[test]
    fn lists_the_worktrees_still_there() {
        let text = "worktree /w/app\nHEAD a\nbranch refs/heads/main\n\n\
            worktree /w/app copy\nHEAD b\ndetached\n\n\
            worktree /w/gone\nHEAD c\nprunable gitdir file points to non-existent location\n\n";
        assert_eq!(
            parse_worktrees(text),
            [
                (PathBuf::from("/w/app"), false),
                (PathBuf::from("/w/app copy"), true)
            ]
        );
        assert!(parse_worktrees("worktree /w/app.git\nbare\n\n").is_empty());
    }

    /// Runs `git` in `folder` with an identity of its own, away from the user's configuration.
    #[cfg(not(windows))]
    fn run(folder: &Path, args: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(folder)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("git runs");
        assert!(status.success(), "git {args:?}");
    }

    // Not on Windows: git refuses the paths `canonicalize` gives there (see `isolation`).
    #[cfg(not(windows))]
    #[test]
    fn reads_a_repository_its_worktree_and_its_branches() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (remote, app, copy) = (root.join("remote.git"), root.join("app"), root.join("copy"));
        std::fs::create_dir(&app).unwrap();
        run(&root, &["init", "--bare", "remote.git"]);
        run(&app, &["init"]);
        std::fs::write(app.join("a.txt"), "one").unwrap();
        run(&app, &["add", "."]);
        run(&app, &["commit", "-m", "first"]);
        // Without a remote, nothing is waiting to be pushed.
        assert!(read(&app).unwrap().is_clean());

        run(
            &app,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        );
        run(&app, &["push", "-u", "origin", "main"]);
        assert_eq!(github_repository(&app), None, "a folder is not on GitHub");
        run(
            &app,
            &["remote", "add", "fork", "git@github.com:Acme/Fork.git"],
        );
        assert_eq!(github_repository(&app).as_deref(), Some("acme/fork"));
        run(&app, &["remote", "remove", "fork"]);
        assert!(read(&app).unwrap().is_clean());

        run(
            &app,
            &["worktree", "add", "-b", "feature", &copy.to_string_lossy()],
        );
        std::fs::write(copy.join("b.txt"), "two").unwrap();
        run(&copy, &["add", "."]);
        run(&copy, &["commit", "-m", "second"]);
        std::fs::write(copy.join("a.txt"), "changed").unwrap();
        std::fs::write(copy.join("new file.txt"), "three").unwrap();

        let state = read(&app).unwrap();
        assert_eq!(state.checkouts.len(), 1, "the repository itself is clean");
        let checkout = &state.checkouts[0];
        assert_eq!(
            checkout.folder.canonicalize().unwrap(),
            copy.canonicalize().unwrap()
        );
        assert_eq!(checkout.branch.as_deref(), Some("feature"));
        assert!(checkout.is_worktree && checkout.last_change_at.is_some());
        assert_eq!((checkout.changed, checkout.untracked), (1, 1));
        assert_eq!(state.unpushed.len(), 1);
        let branch = &state.unpushed[0];
        assert_eq!((branch.name.as_str(), branch.commits), ("feature", 1));
        assert!(branch.never_pushed);

        assert!(state.last_touched_at() >= branch.last_commit_at);

        // From a folder inside it, or its worktree, it is the same repository.
        std::fs::create_dir(app.join("src")).unwrap();
        let folders = [app.join("src"), root.join("nowhere"), copy];
        let states = read_all(&folders);
        let canonical =
            |s: &Option<RepositoryState>| s.as_ref().map(|s| s.root.canonicalize().unwrap());
        assert_eq!(canonical(&states[0]), Some(app.clone()));
        assert_eq!(states[1], None);
        assert_eq!(canonical(&states[2]), Some(app));
    }

    #[test]
    fn a_branch_whose_remote_was_deleted_is_left_out() {
        let text = "main\torigin/main\tahead 2\t1700000000\n\
            merged\torigin/merged\tgone\t1700000000\n\
            fix/login\torigin/main\tahead 1\t1700000000\n\
            local\t\t\t1700000000\n";
        let branches = parse_branches(text);
        let seen: Vec<_> = branches
            .iter()
            .map(|b| (b.name.as_str(), b.never_pushed))
            .collect();
        assert_eq!(
            seen,
            [("main", false), ("fix/login", true), ("local", true)]
        );
        assert_eq!(branches[0].last_commit_at, Some(1_700_000_000_000));
    }
}
