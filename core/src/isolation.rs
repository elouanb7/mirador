//! « Copies isolées » : several agents on the same project at once, each in a copy of its own.
//!
//! A copy is a git worktree on a new branch (`mirador/<task>`), cut from the branch the user
//! picks. It starts from that branch's last commit: what the project has not committed, and the
//! files git ignores, are not in it.
//!
//! Where they go: `~/.mirador/copies/<project>/<task>` ([`crate::paths::copies_dir`]), outside
//! the repository, so that its own `git status`, searches and builds never meet them. Beside
//! each, `<task>.json` ([`Record`]) keeps what git does not know: the branch it goes back to,
//! the request. Only the folders with such a file are listed, brought back or removed here,
//! never a worktree made by someone else. `<project>` holds a [`crate::detect::COPIES_MARKER`]
//! file naming the repository: the sessions of a copy stay with their workspace, even once the
//! copy is removed. Files rather than Mirador's base: a copy stays known whichever Mirador (the
//! released one, the development one) made it.
//!
//! Every write below follows a click of the user's, and none forces anything on its own:
//! - [`integrate`] merges into the base branch where it is checked out, only when nothing there
//!   waits for a commit; a conflict leaves everything as it was, and is said;
//! - [`remove`] refuses a copy whose work would be lost until the caller hands back the very
//!   [`Loss`] the user accepted.
//!
//! Once made, a copy is prepared ([`prepare`]): the files git ignores that the project's
//! settings name ([`config`]) are copied into it, its ports reserved ([`ports`]), the project's
//! commands run; the session's request waits for them. Its `teardown` commands run before it
//! goes.
//!
//! Nothing here knows which agent works in a copy, and nothing is pushed.

use crate::chat_tools::relative_to;
use crate::detect::COPIES_MARKER;
use crate::git_state;
use crate::model::{PermissionMode, Session, SessionState};
use crate::pull_requests::{self, BranchPullRequest, PullRequest};
use crate::server::ServerHandle;
use crate::util::{first_line, fold, now_ms};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

pub mod config;
pub mod ports;
pub mod prepare;
pub mod publish;

use ports::Ports;
use prepare::Preparation;

/// The branches of the copies: `mirador/<task>`.
const BRANCH_PREFIX: &str = "mirador";
/// Longest `<task>` in a branch and a folder.
const MAX_SLUG_CHARS: usize = 40;
/// Longest title kept from the request.
const MAX_TITLE_CHARS: usize = 80;
/// Branches offered to start from, the last committed first.
const MAX_BRANCHES: usize = 40;
/// Repositories of one workspace looked at.
const MAX_REPOSITORIES: usize = 16;
/// Conflicting files named in the sentence.
const MAX_NAMED_FILES: usize = 3;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// A copy writes every file of the project, and a merge may run the user's hooks.
const WRITE_TIMEOUT: Duration = Duration::from_secs(300);

/// One write at a time: two tasks launched together never pick the same name.
static WRITES: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    WRITES.lock().unwrap_or_else(|e| e.into_inner())
}

/// A copy Mirador made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsolatedCopy {
    /// The copy's own folder.
    pub folder: PathBuf,
    /// The repository it was made from.
    pub repository: PathBuf,
    pub branch: String,
    /// The branch it starts from, and goes back to.
    pub base: String,
    /// Where the work starts in it, for a project that is a folder of its repository; empty for
    /// the whole repository.
    pub start_in: PathBuf,
    /// The request's first line.
    pub title: String,
    /// Milliseconds.
    pub created_at: i64,
    /// Its own, for its development servers; `None` when the project wants none.
    pub ports: Option<Ports>,
    /// `None` for a copy made before preparations.
    pub preparation: Option<Preparation>,
    /// Its `teardown` ran: it does not run again when the removal is confirmed after it.
    pub torn_down: bool,
    /// Why its `teardown` failed, the copy being kept.
    pub teardown_failed: Option<String>,
    /// The commands its removal runs: the project's `teardown` as it was when the copy was
    /// prepared, confirmed then with its `setup`.
    pub teardown: Vec<String>,
}

impl IsolatedCopy {
    /// The folder a session Mirador runs starts in. The editor opens the whole copy
    /// ([`Self::folder`]): its window is named after the task, where a folder of the repository
    /// would be named like the project's own.
    pub fn working_folder(&self) -> PathBuf {
        let start = self.folder.join(&self.start_in);
        if start.is_dir() {
            start
        } else {
            self.folder.clone()
        }
    }

    pub fn contains(&self, path: &Path) -> bool {
        path.starts_with(&self.folder)
    }
}

/// `<task>.json`, beside the copy's folder.
#[derive(Debug, Serialize, Deserialize)]
struct Record {
    repository: PathBuf,
    branch: String,
    base: String,
    #[serde(default)]
    start_in: PathBuf,
    #[serde(default)]
    title: String,
    #[serde(default)]
    created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ports: Option<Ports>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preparation: Option<Preparation>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    torn_down: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    teardown_failed: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    teardown: Vec<String>,
}

fn record_path(folder: &Path) -> PathBuf {
    // A copy's name has no dot (`slug`).
    folder.with_extension("json")
}

/// Written whole then put in place: a list read meanwhile never finds half a record.
fn write_record(copy: &IsolatedCopy) -> std::io::Result<()> {
    let record = Record {
        repository: copy.repository.clone(),
        branch: copy.branch.clone(),
        base: copy.base.clone(),
        start_in: copy.start_in.clone(),
        title: copy.title.clone(),
        created_at: copy.created_at,
        ports: copy.ports,
        preparation: copy.preparation.clone(),
        torn_down: copy.torn_down,
        teardown_failed: copy.teardown_failed.clone(),
        teardown: copy.teardown.clone(),
    };
    let path = record_path(&copy.folder);
    let fresh = path.with_extension("json.new");
    std::fs::write(&fresh, serde_json::to_string_pretty(&record)?)?;
    std::fs::rename(&fresh, &path)
}

fn read_record(path: &Path) -> Option<IsolatedCopy> {
    let record: Record = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    Some(IsolatedCopy {
        folder: path.with_extension(""),
        repository: record.repository,
        branch: record.branch,
        base: record.base,
        start_in: record.start_in,
        title: record.title,
        created_at: record.created_at,
        ports: record.ports,
        preparation: record.preparation,
        torn_down: record.torn_down,
        teardown_failed: record.teardown_failed,
        teardown: record.teardown,
    })
}

/// One change to a record at a time.
static RECORDS: Mutex<()> = Mutex::new(());

/// Changes the record of the copy in `folder` as it is on disk now; nothing when it is gone
/// (the copy was removed meanwhile). Returns whether it was changed.
fn update_record(folder: &Path, edit: impl FnOnce(&mut IsolatedCopy)) -> bool {
    let _alone = RECORDS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut copy) = read_record(&record_path(folder)) else {
        return false;
    };
    edit(&mut copy);
    write_record(&copy).is_ok()
}

/// Every copy under `root` made and not removed yet, the newest first.
pub fn list(root: &Path) -> Vec<IsolatedCopy> {
    let inside = |folder: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(folder)
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default()
    };
    let Ok(root) = crate::paths::canonical(root) else {
        return Vec::new();
    };
    let mut copies: Vec<IsolatedCopy> = inside(&root)
        .iter()
        .filter(|project| project.join(COPIES_MARKER).is_file())
        .flat_map(|project| inside(project))
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .filter_map(|path| read_record(&path))
        .collect();
    copies.sort_by(|a, b| (b.created_at, &a.folder).cmp(&(a.created_at, &b.folder)));
    copies
}

/// A repository of a project, where a copy can be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub repository: PathBuf,
    /// See [`IsolatedCopy::start_in`].
    pub start_in: PathBuf,
    /// The branch checked out; `None` when there is none (detached).
    pub branch: Option<String>,
    /// Its local branches, the one checked out first, then the last committed.
    pub branches: Vec<String>,
    /// Files not committed: they will not be in the copy.
    pub uncommitted: usize,
}

/// Where a copy stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyState {
    /// False when its folder was deleted by something else than Mirador.
    pub folder_exists: bool,
    /// The branch checked out in it: the agent may have moved to another one.
    pub branch: Option<String>,
    /// Files changed or new, not committed.
    pub uncommitted: usize,
    /// Commits the base branch does not have.
    pub ahead: usize,
    /// Commits of the base branch it does not have.
    pub behind: usize,
    pub base_exists: bool,
}

/// What removing a copy would destroy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Loss {
    /// Files not committed.
    pub uncommitted: usize,
    /// Commits its base branch does not have.
    pub unmerged: usize,
}

impl Loss {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// « 3 fichiers non commités et 2 commits absents de main seront perdus. »
    pub fn sentence(&self, base: &str) -> String {
        match (self.uncommitted, self.unmerged) {
            (0, commits) => trn!(
                commits,
                "{0} commit absent de {1} sera perdu.",
                "{0} commits absents de {1} seront perdus.",
                base
            ),
            (files, 0) => trn!(
                files,
                "{0} fichier non commité sera perdu.",
                "{0} fichiers non commités seront perdus."
            ),
            (files, commits) => tr!(
                "{0} et {1} seront perdus.",
                uncommitted_files(files),
                trn!(
                    commits,
                    "{0} commit absent de {1}",
                    "{0} commits absents de {1}",
                    base
                )
            ),
        }
    }
}

/// « 3 fichiers non commités ».
pub fn uncommitted_files(count: usize) -> String {
    trn!(
        count,
        "{0} fichier non commité",
        "{0} fichiers non commités"
    )
}

/// A copy brought back into its base branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Integrated {
    pub commits: usize,
    pub base: String,
}

/// A copy removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    /// The last commit of the branch deleted with commits of its own: git keeps it for a while.
    pub last_commit: Option<String>,
    /// Its branch could not go: it is checked out somewhere else.
    pub branch_kept: Option<String>,
    /// What ran in its terminals (« pnpm dev »), closed with it.
    pub stopped: Vec<String>,
}

/// Why nothing was done, in a sentence to show as it is.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IsolationError {
    #[error("{}", tr!("Git n’est pas installé : une copie isolée en a besoin."))]
    NoGit,
    #[error("{}", tr!("{0} n’est pas un dépôt git : une copie isolée part d’un dépôt.", .0))]
    NotARepository(String),
    #[error("{}", tr!("{0} n’a pas encore de commit : une copie isolée part d’un commit.", .0))]
    NoCommit(String),
    #[error("{}", tr!("{0} n’est sur aucune branche : la branche de départ est à choisir.", .0))]
    NoCurrentBranch(String),
    #[error("{}", tr!("La branche {0} n’existe plus.", .0))]
    UnknownBranch(String),
    #[error("{}", tr!("Le dossier de la copie est introuvable."))]
    FolderMissing,
    #[error("{}", tr!("La copie n’est sur aucune branche : ses commits ne peuvent pas être intégrés."))]
    CopyDetached,
    #[error("{}", trn!(
        *.0,
        "{0} fichier non commité dans la copie : à commiter avant d’intégrer.",
        "{0} fichiers non commités dans la copie : à commiter avant d’intégrer."
    ))]
    CopyNotCommitted(usize),
    #[error("{}", tr!("Aucun commit à intégrer dans {0}.", .0))]
    NothingToIntegrate(String),
    #[error("{}", tr!(
        "La branche {0} n’est ouverte dans aucun dossier : l’ouvrir dans le projet, puis intégrer.", .0
    ))]
    BaseNotCheckedOut(String),
    #[error("{}", trn!(
        *.files,
        "{0} fichier non commité dans {1} : à commiter avant d’intégrer.",
        "{0} fichiers non commités dans {1} : à commiter avant d’intégrer.",
        .project
    ))]
    ProjectNotCommitted { files: usize, project: String },
    #[error("{}", tr!("Une fusion est déjà en cours dans {0} : la terminer avant d’intégrer.", .0))]
    AlreadyMerging(String),
    #[error("{}", tr!(
        "Conflit avec {0} dans {1}. Rien n’a été intégré. Fusionner {0} dans la copie pour le résoudre, puis intégrer à nouveau.",
        .base, named(.files)
    ))]
    Conflict { base: String, files: Vec<String> },
    #[error("{}", tr!(
        "L’intégration s’est arrêtée et n’a pas pu être annulée : à terminer avec git dans {0}.", .0
    ))]
    NotAborted(String),
    #[error("{}", .0.sentence(.1))]
    WouldLose(Loss, String),
    #[error("{}", tr!("Une session travaille dans cette copie : attendre la fin de son tour."))]
    SessionAtWork,
    #[error("{}", tr!("Une session est ouverte dans cette copie : l’arrêter avant de supprimer la copie."))]
    SessionOpen,
    #[error("{}", tr!("Une publication est en cours dans cette copie : attendre sa fin."))]
    Publishing,
    #[error("{}", tr!(
        "La pull request n’a pas fusionné tout ce que la copie contient : la supprimer depuis la page du projet, qui dit ce qui serait perdu."
    ))]
    NotAllMerged,
    #[error("{}", tr!("Le dossier des copies ne peut pas être créé : {0}", .0))]
    Folder(String),
    #[error("{}", tr!("Git a refusé : {0}", .0))]
    Git(String),
    #[error("{}", tr!("Le script de fin de la copie a échoué : {0} La copie est gardée.", .0))]
    TeardownFailed(String),
    #[error("{}", tr!("Les commandes des copies de ce projet sont à confirmer avant de les lancer."))]
    CommandsNotConfirmed,
}

type Result<T> = std::result::Result<T, IsolationError>;

/// « a.rs, b.rs et 4 autres ».
fn named(files: &[String]) -> String {
    let shown = files[..files.len().min(MAX_NAMED_FILES)].join(", ");
    match files.len().saturating_sub(MAX_NAMED_FILES) {
        0 if files.is_empty() => tr!("des fichiers modifiés des deux côtés").to_string(),
        0 => shown,
        more => trn!(more, "{1} et {0} autre", "{1} et {0} autres", shown),
    }
}

// Reading

/// The repositories of a project's folders, where a copy can be made. One without a commit, or
/// where git does not answer, is left out.
pub fn sources(folders: &[PathBuf]) -> Vec<Source> {
    let mut found: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    for folder in folders {
        let Some(root) = repository_root(folder) else {
            continue;
        };
        if let Some((_, inside)) = found.iter_mut().find(|(known, _)| *known == root) {
            inside.push(folder.clone());
        } else if found.len() < MAX_REPOSITORIES {
            found.push((root, vec![folder.clone()]));
        }
    }
    std::thread::scope(|scope| {
        let reads: Vec<_> = found
            .iter()
            .map(|(root, inside)| scope.spawn(move || source(root, inside)))
            .collect();
        reads
            .into_iter()
            .filter_map(|read| read.join().ok().flatten())
            .collect()
    })
}

fn source(root: &Path, inside: &[PathBuf]) -> Option<Source> {
    let status = status(root).ok()?;
    let mut branches: Vec<String> = read(
        root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:lstrip=2)",
            "refs/heads",
        ],
    )
    .ok()?
    .lines()
    .map(str::to_string)
    .collect();
    if branches.is_empty() {
        return None;
    }
    if let Some(at) = status
        .branch
        .as_ref()
        .and_then(|current| branches.iter().position(|b| b == current))
    {
        branches[..=at].rotate_right(1);
    }
    branches.truncate(MAX_BRANCHES);
    let start_in = match inside {
        [folder] => crate::paths::canonical(folder)
            .ok()?
            .strip_prefix(root)
            .map(Path::to_path_buf)
            .unwrap_or_default(),
        _ => PathBuf::new(),
    };
    Some(Source {
        repository: root.to_path_buf(),
        start_in,
        branch: status.branch,
        branches,
        uncommitted: status.changed + status.untracked,
    })
}

/// The top folder of the repository holding `folder`.
fn repository_root(folder: &Path) -> Option<PathBuf> {
    let root = read(folder, &["rev-parse", "--show-toplevel"]).ok()?;
    crate::paths::canonical(root.trim_end_matches('\n')).ok()
}

/// Where a copy stands now.
pub fn state(copy: &IsolatedCopy) -> Result<CopyState> {
    let folder_exists = copy.folder.is_dir();
    let status = if folder_exists {
        status(&copy.folder)?
    } else {
        Status::default()
    };
    let base_exists = branch_commit(&copy.repository, &copy.base).is_some();
    // Its commits are read where they are: in the copy, else from its branch.
    let (at, tip) = if folder_exists {
        (&copy.folder, "HEAD".to_string())
    } else {
        (&copy.repository, branch_ref(&copy.branch))
    };
    let (mut ahead, mut behind) = (0, 0);
    if base_exists && (folder_exists || branch_commit(at, &copy.branch).is_some()) {
        let range = format!("{}...{tip}", branch_ref(&copy.base));
        let counts = read(at, &["rev-list", "--left-right", "--count", &range])?;
        let mut counts = counts.split_whitespace().filter_map(|n| n.parse().ok());
        behind = counts.next().unwrap_or(0);
        ahead = counts.next().unwrap_or(0);
    }
    Ok(CopyState {
        folder_exists,
        branch: status.branch,
        uncommitted: status.changed + status.untracked,
        ahead,
        behind,
        base_exists,
    })
}

/// What removing the copy would destroy now. Commits kept by the branch the agent moved to are
/// not lost: only the copy's own branch goes.
pub fn loss(copy: &IsolatedCopy) -> Result<Loss> {
    let mut uncommitted = 0;
    let mut tips = Vec::new();
    let mut kept = Vec::new();
    if copy.folder.is_dir() {
        let status = status(&copy.folder)?;
        uncommitted = status.changed + status.untracked;
        match status.branch {
            None => tips.push(
                read(&copy.folder, &["rev-parse", "HEAD"])?
                    .trim()
                    .to_string(),
            ),
            Some(branch) if branch != copy.branch => kept.push(branch_ref(&branch)),
            Some(_) => {}
        }
    }
    if branch_commit(&copy.repository, &copy.branch).is_some() {
        tips.push(branch_ref(&copy.branch));
    }
    if tips.is_empty() {
        return Ok(Loss {
            uncommitted,
            unmerged: 0,
        });
    }
    if branch_commit(&copy.repository, &copy.base).is_some() {
        kept.push(branch_ref(&copy.base));
    } else {
        // Its base branch is gone: what any other branch or remote has is safe.
        kept.push(format!("--exclude={}", copy.branch));
        kept.extend(["--branches".to_string(), "--remotes".to_string()]);
    }
    let mut args = vec!["rev-list".to_string(), "--count".to_string()];
    args.extend(tips);
    args.push("--not".to_string());
    args.extend(kept);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let unmerged = read(&copy.repository, &args)?;
    Ok(Loss {
        uncommitted,
        unmerged: unmerged
            .trim()
            .parse()
            .map_err(|_| IsolationError::Git(unmerged))?,
    })
}

// Writing: each on the user's click

/// What a new copy is named after.
#[derive(Debug, Clone, Copy)]
pub struct CopyName<'a> {
    /// The request, or the issue's title: its first line names the copy, its folder and, without
    /// `branch`, its branch.
    pub task: &'a str,
    /// The branch asked for: the one Linear suggests for its issue, so that Linear follows the
    /// pull request. Taken already, or a name git refuses: the nearest free one, which still
    /// holds the issue's identifier.
    pub branch: Option<&'a str>,
}

impl<'a> From<&'a str> for CopyName<'a> {
    fn from(task: &'a str) -> Self {
        Self { task, branch: None }
    }
}

/// Makes a copy of `source` under `root`, on a new branch cut from `base` (the branch checked
/// out when `None`), named after the task. Nothing of it stays when it fails.
pub fn create<'a>(
    root: &Path,
    source: &Source,
    base: Option<&str>,
    name: impl Into<CopyName<'a>>,
    now: i64,
) -> Result<IsolatedCopy> {
    create_with_ports(root, source, base, name, now, 0)
}

/// [`create`], with a range of `ports` of its own, that no other copy under `root` holds.
pub fn create_with_ports<'a>(
    root: &Path,
    source: &Source,
    base: Option<&str>,
    name: impl Into<CopyName<'a>>,
    now: i64,
    ports: u16,
) -> Result<IsolatedCopy> {
    let CopyName { task, branch } = name.into();
    let _alone = one_at_a_time();
    let repository = &source.repository;
    let project = folder_name(repository);
    if repository_root(repository).as_ref() != Some(repository) {
        return Err(IsolationError::NotARepository(project));
    }
    if read(repository, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_err() {
        return Err(IsolationError::NoCommit(project));
    }
    let base = match base {
        Some(base) => base.to_string(),
        None => status(repository)?
            .branch
            .ok_or(IsolationError::NoCurrentBranch(project))?,
    };
    let start = branch_commit(repository, &base)
        .ok_or_else(|| IsolationError::UnknownBranch(base.clone()))?;

    let group = project_folder(root, repository)?;
    let (branch, folder) = free_name(repository, &group, &slug(task), branch)?;
    let added = write(
        repository,
        &[
            "worktree".as_ref(),
            "add".as_ref(),
            "--no-track".as_ref(),
            "-b".as_ref(),
            branch.as_ref(),
            folder.as_os_str(),
            branch_ref(&base).as_ref(),
        ],
    );
    if let Err(error) = added {
        // A `post-checkout` hook of the user's that fails makes git fail, the copy being ready.
        let ready = status(&folder)
            .is_ok_and(|s| s.branch.as_deref() == Some(branch.as_str()) && s.changed == 0);
        if !ready {
            undo_creation(repository, &folder, &branch, &start);
            return Err(error);
        }
    }
    let title = first_line(task, MAX_TITLE_CHARS);
    let taken: Vec<Ports> = list(root).iter().filter_map(|copy| copy.ports).collect();
    let copy = IsolatedCopy {
        repository: repository.clone(),
        start_in: source.start_in.clone(),
        title: if title.is_empty() {
            folder_name(&folder)
        } else {
            title
        },
        folder,
        branch,
        base,
        created_at: now,
        ports: ports::reserve(ports, &taken, ports::is_free),
        preparation: None,
        torn_down: false,
        teardown_failed: None,
        teardown: Vec::new(),
    };
    if let Err(error) = write_record(&copy) {
        // Nobody would find it again.
        undo_creation(repository, &copy.folder, &copy.branch, &start);
        return Err(IsolationError::Folder(error.to_string()));
    }
    Ok(copy)
}

/// Takes back what a failed [`create`] left: neither the folder nor the branch was there before.
fn undo_creation(repository: &Path, folder: &Path, branch: &str, start: &str) {
    if folder.exists() {
        let _ = write(
            repository,
            &[
                "worktree".as_ref(),
                "remove".as_ref(),
                "--force".as_ref(),
                folder.as_os_str(),
            ],
        );
    }
    if branch_commit(repository, branch).as_deref() == Some(start) {
        let _ = write(
            repository,
            &["branch".as_ref(), "-D".as_ref(), branch.as_ref()],
        );
    }
}

/// Merges the copy's branch into its base branch, in the folder where that one is checked out,
/// as `git merge` does there (the user's own configuration and hooks). A conflict is seen
/// before anything is touched; a merge that stops is undone. Nothing is pushed.
pub fn integrate(copy: &IsolatedCopy) -> Result<Integrated> {
    let _alone = one_at_a_time();
    let state = state(copy)?;
    if !state.folder_exists {
        return Err(IsolationError::FolderMissing);
    }
    if !state.base_exists {
        return Err(IsolationError::UnknownBranch(copy.base.clone()));
    }
    if state.uncommitted > 0 {
        return Err(IsolationError::CopyNotCommitted(state.uncommitted));
    }
    let branch = state.branch.ok_or(IsolationError::CopyDetached)?;
    if state.ahead == 0 {
        return Err(IsolationError::NothingToIntegrate(copy.base.clone()));
    }
    let target = checkout_of(&copy.repository, &copy.base)?
        .ok_or_else(|| IsolationError::BaseNotCheckedOut(copy.base.clone()))?;
    if is_merging(&target) {
        return Err(IsolationError::AlreadyMerging(folder_name(&target)));
    }
    // New files do not count: git refuses on its own to write over one of them.
    let waiting = status(&target)?.changed;
    if waiting > 0 {
        return Err(IsolationError::ProjectNotCommitted {
            files: waiting,
            project: folder_name(&target),
        });
    }
    if let Some(files) = conflicts(&target, &copy.base, &branch) {
        return Err(IsolationError::Conflict {
            base: copy.base.clone(),
            files,
        });
    }
    merge(&target, &copy.base, &branch)?;
    Ok(Integrated {
        commits: state.ahead,
        base: copy.base.clone(),
    })
}

/// The files that would conflict, without touching any folder; `None` when there is none, or
/// when this git cannot tell (before 2.38): [`merge`] then finds out.
fn conflicts(repository: &Path, base: &str, branch: &str) -> Option<Vec<String>> {
    let (base, branch) = (branch_ref(base), branch_ref(branch));
    let output = run(
        repository,
        &[
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            "-z",
            &base,
            &branch,
        ],
        READ_TIMEOUT,
        Access::Read,
    )
    .ok()?;
    // 1: conflicts, the tree then the files; 0: none; anything else: not understood.
    (output.code == Some(1)).then(|| {
        output
            .text
            .split('\0')
            .skip(1)
            .filter(|file| !file.is_empty())
            .map(str::to_string)
            .collect()
    })
}

/// `git merge` in `target`, where no merge is going on and nothing waits for a commit. One that
/// stops is undone: `target` is then as it was.
fn merge(target: &Path, base: &str, branch: &str) -> Result<()> {
    let before = read(target, &["rev-parse", "HEAD"])?;
    let merged = write(
        target,
        &[
            "merge".as_ref(),
            "--no-edit".as_ref(),
            // Over a `mergeOptions` of the user's that would leave the merge half done.
            "--commit".as_ref(),
            "--no-squash".as_ref(),
            branch_ref(branch).as_ref(),
        ],
    );
    let Err(error) = merged else {
        return Ok(());
    };
    let files: Vec<String> = read(target, &["diff", "--name-only", "--diff-filter=U", "-z"])
        .unwrap_or_default()
        .split('\0')
        .filter(|file| !file.is_empty())
        .map(str::to_string)
        .collect();
    if is_merging(target) {
        let _ = write(target, &["merge".as_ref(), "--abort".as_ref()]);
    }
    let untouched = !is_merging(target)
        && read(target, &["rev-parse", "HEAD"]).is_ok_and(|head| head == before)
        && status(target).is_ok_and(|s| s.changed == 0);
    if !untouched {
        return Err(IsolationError::NotAborted(folder_name(target)));
    }
    Err(if files.is_empty() {
        error
    } else {
        IsolationError::Conflict {
            base: base.to_string(),
            files,
        }
    })
}

/// Removes a copy: its folder and its branch. Refused while work would be lost
/// ([`IsolationError::WouldLose`]), unless `accepted` is exactly that loss: what the user read
/// before confirming. Work added since is never taken with it.
pub fn remove(copy: &IsolatedCopy, accepted: Option<Loss>) -> Result<Removed> {
    let _alone = one_at_a_time();
    let loss = loss(copy)?;
    if !loss.is_empty() && accepted != Some(loss) {
        return Err(IsolationError::WouldLose(loss, copy.base.clone()));
    }
    let tip = branch_commit(&copy.repository, &copy.branch);
    let mut args: Vec<&std::ffi::OsStr> = vec!["worktree".as_ref(), "remove".as_ref()];
    if loss.uncommitted > 0 {
        // The user accepted to lose these files; without them, git checks by itself too.
        args.push("--force".as_ref());
    }
    args.push(copy.folder.as_os_str());
    let removed = write(&copy.repository, &args);
    // A folder deleted by hand may be forgotten by git already.
    if copy.folder.exists() {
        removed?;
    }
    let mut outcome = Removed::default();
    if let Some(tip) = tip {
        // Never a commit that came in between.
        let unchanged = branch_commit(&copy.repository, &copy.branch).as_ref() == Some(&tip);
        let deleted = unchanged
            && write(
                &copy.repository,
                &["branch".as_ref(), "-D".as_ref(), copy.branch.as_ref()],
            )
            .is_ok();
        if !deleted {
            outcome.branch_kept = Some(copy.branch.clone());
        } else if loss.unmerged > 0 {
            outcome.last_commit = Some(tip.chars().take(10).collect());
        }
    }
    let _ = std::fs::remove_file(record_path(&copy.folder));
    let _ = std::fs::remove_file(prepare::log_path(copy));
    Ok(outcome)
}

/// The files that go with a task, as its copy has them: `mentions` (relative to `project`, the
/// folder they were picked in) and `attachments` (absolute paths). One the copy does not have,
/// not committed yet, is handed over as a joined file. `start`: the copy's folder the session
/// starts in, what the mentions returned are relative to.
pub fn files_in_copy(
    copy: &IsolatedCopy,
    start: &Path,
    project: &Path,
    mentions: &[String],
    attachments: &[PathBuf],
) -> (Vec<String>, Vec<PathBuf>) {
    let in_copy = |path: &Path| {
        let path = crate::paths::canonical(path).ok()?;
        let twin = copy.folder.join(path.strip_prefix(&copy.repository).ok()?);
        twin.exists().then_some(twin)
    };
    let mut kept = Vec::new();
    let mut joined = Vec::new();
    for mention in mentions {
        let original = project.join(mention.trim().trim_start_matches('@'));
        match in_copy(&original) {
            Some(twin) => match twin.strip_prefix(start) {
                // `src/app.txt`, on Windows too.
                Ok(_) => kept.push(relative_to(&twin, start).unwrap_or_else(|| ".".into())),
                Err(_) if twin.is_file() => joined.push(twin),
                Err(_) => kept.push(twin.to_string_lossy().into_owned()),
            },
            None if original.is_file() => joined.push(original),
            None => kept.push(mention.clone()),
        }
    }
    joined.extend(
        attachments
            .iter()
            .map(|file| in_copy(file).unwrap_or_else(|| file.clone())),
    );
    (kept, joined)
}

/// The project's folder of copies under `root`, where its personal settings are; `None` while
/// it has none.
fn personal_folder(root: &Path, repository: &Path) -> Option<PathBuf> {
    let root = crate::paths::canonical(root).ok()?;
    std::fs::read_dir(&root)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|folder| {
            std::fs::read_to_string(folder.join(COPIES_MARKER))
                .is_ok_and(|owner| owner.lines().next().map(Path::new) == Some(repository))
        })
}

/// The commands of a project the user confirmed last, in its folder of copies: a name with a dot,
/// which no copy's record has.
const CONFIRMED_FILE: &str = "confirmed.commands.json";

/// The commands of `repository` the user confirmed last; `None` before any.
fn confirmed_commands(root: &Path, repository: &Path) -> Option<config::ProjectCommands> {
    let file = personal_folder(root, repository)?.join(CONFIRMED_FILE);
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// What of `settings` the user is still to confirm: the commands a file of `repository` asks,
/// unless they are those confirmed last. With the file they come from.
fn commands_to_confirm(
    root: &Path,
    repository: &Path,
    settings: &config::CopySettings,
) -> Option<(config::ProjectCommands, PathBuf)> {
    let (commands, file) = settings.repository_commands(repository)?;
    (confirmed_commands(root, repository).as_ref() != Some(&commands)).then_some((commands, file))
}

/// [`prepare::environment`] of the copy holding `folder`; nothing outside the copies.
pub fn copy_environment(folder: &Path) -> Vec<(String, String)> {
    let folder = crate::paths::canonical(folder).unwrap_or_else(|_| folder.to_path_buf());
    list(&crate::paths::copies_dir())
        .iter()
        .find(|copy| copy.contains(&folder))
        .map(prepare::environment)
        .unwrap_or_default()
}

// Names

/// `<root>/<project>`, with the file that names its repository; `<project>-2` when another
/// repository of that name already has it.
fn project_folder(root: &Path, repository: &Path) -> Result<PathBuf> {
    let failed = |e: std::io::Error| IsolationError::Folder(e.to_string());
    std::fs::create_dir_all(root).map_err(failed)?;
    let root = crate::paths::canonical(root).map_err(failed)?;
    let name = match slug(&folder_name(repository)) {
        name if name.is_empty() => "projet".to_string(),
        name => name,
    };
    for number in 1.. {
        let folder = root.join(numbered(&name, number));
        let marker = folder.join(COPIES_MARKER);
        if !folder.exists() {
            std::fs::create_dir(&folder).map_err(failed)?;
            std::fs::write(&marker, format!("{}\n", repository.display())).map_err(failed)?;
            return Ok(folder);
        }
        let owner = std::fs::read_to_string(&marker).unwrap_or_default();
        if owner.lines().next().map(Path::new) == Some(repository) {
            return Ok(folder);
        }
    }
    unreachable!("a free number always comes")
}

/// A branch and a folder nothing uses, for this task; on the branch `asked` for, or the nearest.
fn free_name(
    repository: &Path,
    group: &Path,
    slug: &str,
    asked: Option<&str>,
) -> Result<(String, PathBuf)> {
    let slug = if slug.is_empty() { "tache" } else { slug };
    let known: HashSet<PathBuf> = worktrees(repository)?.into_iter().map(|w| w.0).collect();
    let is_free = |folder: &Path| {
        !folder.exists() && !record_path(folder).exists() && !known.contains(folder)
    };
    if let Some(asked) = asked.and_then(|name| usable_branch(repository, name)) {
        let branch = first_free(&asked, |name| !is_taken(repository, name));
        let folder = first_free(slug, |name| is_free(&group.join(name)));
        return Ok((branch, group.join(folder)));
    }
    // Git cannot hold both a branch `mirador` and a branch `mirador/…`.
    let separator = if branch_commit(repository, BRANCH_PREFIX).is_some() {
        '-'
    } else {
        '/'
    };
    let branch = |name: &str| format!("{BRANCH_PREFIX}{separator}{name}");
    let name = first_free(slug, |name| {
        is_free(&group.join(name)) && branch_commit(repository, &branch(name)).is_none()
    });
    Ok((branch(&name), group.join(name)))
}

/// `name`, `name-2`, `name-3`…: the first one that `is_free`.
fn first_free(name: &str, is_free: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|number| numbered(name, number))
        .find(|name| is_free(name))
        .unwrap_or_default()
}

/// The name asked for as git takes it: flattened (`elouan-elo-142`) when a branch stands where
/// one of its folders would (`elouan`); `None` when git refuses it.
fn usable_branch(repository: &Path, name: &str) -> Option<String> {
    let name = name.trim();
    // An option to git, never a branch.
    if name.is_empty() || name.starts_with('-') {
        return None;
    }
    read(repository, &["check-ref-format", &branch_ref(name)]).ok()?;
    let blocked = name
        .match_indices('/')
        .any(|(at, _)| branch_commit(repository, &name[..at]).is_some());
    Some(if blocked {
        name.replace('/', "-")
    } else {
        name.to_string()
    })
}

/// A branch of that name is there, or was pushed by someone: starting it anew would refuse the
/// push.
fn is_taken(repository: &Path, name: &str) -> bool {
    branch_commit(repository, name).is_some()
        || read(
            repository,
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(refname)",
                &format!("refs/remotes/*/{name}"),
            ],
        )
        .is_ok_and(|found| !found.trim().is_empty())
}

fn numbered(name: &str, number: usize) -> String {
    if number == 1 {
        name.to_string()
    } else {
        format!("{name}-{number}")
    }
}

/// « Corrige l’export PDF des tournées » : `corrige-l-export-pdf-des-tournees`, whole words.
fn slug(text: &str) -> String {
    let folded = fold(first_line(text, 200).as_str());
    let words = folded
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());
    let mut slug = String::new();
    for word in words {
        if slug.is_empty() {
            slug.extend(word.chars().take(MAX_SLUG_CHARS));
        } else if slug.len() + 1 + word.len() <= MAX_SLUG_CHARS {
            slug.push('-');
            slug.push_str(word);
        } else {
            break;
        }
    }
    slug
}

/// A folder's name, as the sentences give it.
pub fn folder_name(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

// Git

#[derive(Debug, Default)]
struct Status {
    branch: Option<String>,
    /// Files git follows, changed, added, removed or in conflict.
    changed: usize,
    untracked: usize,
}

fn status(folder: &Path) -> Result<Status> {
    let text = read(
        folder,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
        ],
    )?;
    let mut status = Status::default();
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        if let Some(head) = entry.strip_prefix("# branch.head ") {
            status.branch = (head != "(detached)").then(|| head.to_string());
            continue;
        }
        match entry.as_bytes().first() {
            Some(b'?') => status.untracked += 1,
            Some(b'1' | b'u') => status.changed += 1,
            Some(b'2') => {
                status.changed += 1;
                // A renamed file: its old path follows, on its own.
                entries.next();
            }
            _ => {}
        }
    }
    Ok(status)
}

fn branch_ref(branch: &str) -> String {
    format!("refs/heads/{branch}")
}

/// The last commit of a local branch; `None` when there is no such branch.
fn branch_commit(repository: &Path, branch: &str) -> Option<String> {
    let commit = read(
        repository,
        &["rev-parse", "--verify", "--quiet", &branch_ref(branch)],
    )
    .ok()?;
    Some(commit.trim().to_string())
}

/// Every checkout of the repository git knows, with its branch.
fn worktrees(repository: &Path) -> Result<Vec<(PathBuf, Option<String>)>> {
    let text = read(repository, &["worktree", "list", "--porcelain"])?;
    Ok(text
        .split("\n\n")
        .filter_map(|block| {
            let folder = block.lines().find_map(|l| l.strip_prefix("worktree "))?;
            let branch = block
                .lines()
                .find_map(|l| l.strip_prefix("branch refs/heads/"));
            Some((PathBuf::from(folder), branch.map(str::to_string)))
        })
        .collect())
}

/// The folder where `branch` is checked out: the repository's own first.
fn checkout_of(repository: &Path, branch: &str) -> Result<Option<PathBuf>> {
    if status(repository)?.branch.as_deref() == Some(branch) {
        return Ok(Some(repository.to_path_buf()));
    }
    Ok(worktrees(repository)?
        .into_iter()
        .find(|(folder, on)| on.as_deref() == Some(branch) && folder.is_dir())
        .map(|(folder, _)| folder))
}

/// Those of `paths` (from the repository's top folder) git ignores there: not followed, and
/// named by a `.gitignore`, `.git/info/exclude` or the user's own excludes.
/// A path git would have to quote (a line break, a quote in its name) is taken as not ignored:
/// it stays out of the copy. On Windows git quotes `\` too: it is given `/`, which names the same
/// path.
fn ignored(repository: &Path, paths: &[PathBuf]) -> Result<HashSet<PathBuf>> {
    let mut args: Vec<std::ffi::OsString> = ["-c", "core.quotePath=false", "check-ignore", "--"]
        .iter()
        .map(Into::into)
        .collect();
    args.extend(paths.iter().map(|path| {
        if cfg!(windows) {
            path.to_string_lossy().replace('\\', "/").into()
        } else {
            path.as_os_str().to_os_string()
        }
    }));
    let output = run(repository, &args, READ_TIMEOUT, Access::Read)?;
    // 1: none of them is ignored.
    if !matches!(output.code, Some(0 | 1)) {
        return Err(output
            .success()
            .err()
            .unwrap_or_else(|| IsolationError::Git(String::new())));
    }
    Ok(output
        .text
        .lines()
        .filter(|path| !path.is_empty() && !path.starts_with('"'))
        .map(PathBuf::from)
        .collect())
}

/// A merge, a cherry-pick or a revert of the user's is not finished there.
fn is_merging(folder: &Path) -> bool {
    ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD"]
        .iter()
        .any(|head| read(folder, &["rev-parse", "--verify", "--quiet", head]).is_ok())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    /// Takes no lock: an agent's commit never fails because Mirador was looking.
    Read,
    Write,
}

struct Output {
    /// `None`: stopped by a signal.
    code: Option<i32>,
    text: String,
    errors: String,
}

impl Output {
    fn success(self) -> Result<String> {
        if self.code == Some(0) {
            return Ok(self.text);
        }
        // Git says why on one of them, after its hooks' own lines.
        let said = |text: &str| {
            let lines: Vec<&str> = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            lines
                .iter()
                .find_map(|l| {
                    l.strip_prefix("fatal: ")
                        .or_else(|| l.strip_prefix("error: "))
                })
                .or_else(|| lines.last().copied())
                .map(|line| crate::util::truncate(line, 200))
        };
        Err(IsolationError::Git(
            said(&self.errors)
                .or_else(|| said(&self.text))
                .unwrap_or_else(|| tr!("raison inconnue").to_string()),
        ))
    }
}

fn read(folder: &Path, args: &[&str]) -> Result<String> {
    run(folder, args, READ_TIMEOUT, Access::Read)?.success()
}

fn write(folder: &Path, args: &[&std::ffi::OsStr]) -> Result<String> {
    run(folder, args, WRITE_TIMEOUT, Access::Write)?.success()
}

/// The user's own `git`, which never asks anything: no prompt, no editor, no program started by
/// the repository's `core.fsmonitor`.
fn run<S: AsRef<std::ffi::OsStr>>(
    folder: &Path,
    args: &[S],
    timeout: Duration,
    access: Access,
) -> Result<Output> {
    let mut command = crate::util::command("git");
    command
        .arg("-C")
        .arg(folder)
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        // Set by a git that started Mirador, they would name another repository.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match access {
        Access::Read => {
            command.env("GIT_OPTIONAL_LOCKS", "0");
        }
        Access::Write => {
            // Git LFS and the user's hooks are found where their terminal finds them: an app
            // opened from the Finder knows only the system's folders.
            let environment = crate::hosted::login_env::login_environment();
            if let Some((_, path)) = environment.iter().find(|(name, _)| name == "PATH") {
                command.env("PATH", path);
            }
        }
    }
    let mut child = command.spawn().map_err(|_| IsolationError::NoGit)?;
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        let (sender, text) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            let _ = sender.send(String::from_utf8_lossy(&bytes).into_owned());
        });
        text
    };
    let text = drain(child.stdout.take().map(|p| Box::new(p) as _));
    let errors = drain(child.stderr.take().map(|p| Box::new(p) as _));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(IsolationError::Git(
                    tr!("pas de réponse à temps").to_string(),
                ));
            }
        }
    };
    Ok(Output {
        code: status.code(),
        // A program a hook left running may keep them open: what git said is not worth the wait.
        text: text.recv_timeout(READ_TIMEOUT).unwrap_or_default(),
        errors: errors.recv_timeout(READ_TIMEOUT).unwrap_or_default(),
    })
}

// Sessions

/// The session last active in the copy.
pub fn session_in<'a>(sessions: &'a [Session], copy: &IsolatedCopy) -> Option<&'a Session> {
    sessions
        .iter()
        .filter(|session| copy.contains(&session.cwd))
        .max_by_key(|session| session.last_activity_at)
}

/// A session is in the middle of its work, or waits for the user, in the copy.
fn is_at_work(sessions: &[Session], copy: &IsolatedCopy) -> bool {
    sessions.iter().any(|session| {
        copy.contains(&session.cwd)
            && matches!(session.state, SessionState::Running | SessionState::Waiting)
    })
}

/// A copy as a workspace's page lists it.
#[derive(Debug, Clone)]
pub struct ListedCopy {
    pub copy: IsolatedCopy,
    /// Where it stands and what removing it would lose; the sentence when git does not say.
    pub state: std::result::Result<(CopyState, Loss), String>,
    pub session: Option<Session>,
    /// Why « Intégrer » would refuse for what is known already; `None` when it can be tried.
    pub cannot_integrate: Option<String>,
    /// What runs in its terminals (« pnpm dev »): removing it stops that.
    pub running: Vec<String>,
}

/// Why a new task starts in a copy without the user asking ([`ServerHandle::copy_by_default`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyReason {
    /// Its project's settings ask it for every task.
    Project,
    /// Another session works or waits in the project's own folders.
    Busy,
    /// The task goes with « Accès complet ».
    FullAccess,
}

impl ServerHandle {
    /// The repositories of a workspace where a copy can be made. Runs git: call it off the main
    /// thread.
    pub fn copy_sources(&self, workspace_id: i64) -> std::result::Result<Vec<Source>, String> {
        if !git_state::is_available() {
            return Ok(Vec::new());
        }
        Ok(sources(&self.folders_of(workspace_id)?))
    }

    /// Every copy Mirador made and did not remove, the newest first.
    pub fn isolated_copies(&self) -> Vec<IsolatedCopy> {
        list(&crate::paths::copies_dir())
    }

    fn folders_of(&self, workspace_id: i64) -> std::result::Result<Vec<PathBuf>, String> {
        self.all_workspaces()?
            .into_iter()
            .find(|workspace| workspace.id == workspace_id)
            .map(|workspace| workspace.folders)
            .ok_or_else(|| tr!("Workspace n° {0} introuvable.", workspace_id))
    }

    /// The copy `folder` is in, if it is in one that is still there.
    pub fn copy_holding(&self, folder: &Path) -> Option<IsolatedCopy> {
        self.isolated_copies()
            .into_iter()
            .find(|copy| copy.contains(folder) && copy.folder.is_dir())
    }

    /// The copies of a workspace's repositories, the newest first. Runs git in each: call it off
    /// the main thread.
    pub fn workspace_copies(
        &self,
        workspace_id: i64,
    ) -> std::result::Result<Vec<ListedCopy>, String> {
        let folders = self.folders_of(workspace_id)?;
        let copies: Vec<IsolatedCopy> = self
            .isolated_copies()
            .into_iter()
            .filter(|copy| {
                let repository = &copy.repository;
                folders
                    .iter()
                    .any(|f| f.starts_with(repository) || repository.starts_with(f))
            })
            .collect();
        if copies.is_empty() {
            return Ok(Vec::new());
        }
        if !git_state::is_available() {
            return Err(IsolationError::NoGit.to_string());
        }
        let sessions = self.snapshot()?.sessions;
        let mut read: Vec<ListedCopy> = std::thread::scope(|scope| {
            let reads: Vec<_> = copies
                .into_iter()
                .map(|copy| {
                    let sessions = &sessions;
                    scope.spawn(move || listed(copy, sessions))
                })
                .collect();
            reads.into_iter().filter_map(|r| r.join().ok()).collect()
        });
        for listed in &mut read {
            listed.running = self.commands_running_in(&listed.copy.folder);
        }
        Ok(read)
    }

    /// Makes the copy a task starts in, and remembers it. `repository`: one of
    /// [`Self::copy_sources`]. On the user's click, off the main thread.
    pub fn create_copy<'a>(
        &self,
        workspace_id: i64,
        repository: &Path,
        base: Option<&str>,
        name: impl Into<CopyName<'a>>,
    ) -> std::result::Result<IsolatedCopy, String> {
        if !git_state::is_available() {
            return Err(IsolationError::NoGit.to_string());
        }
        let source = self
            .copy_sources(workspace_id)?
            .into_iter()
            .find(|source| source.repository == repository)
            .ok_or_else(|| IsolationError::NotARepository(folder_name(repository)).to_string())?;
        let root = crate::paths::copies_dir();
        let settings = self.copy_settings(repository).map_err(|e| e.to_string())?;
        if commands_to_confirm(&root, repository, &settings).is_some() {
            return Err(IsolationError::CommandsNotConfirmed.to_string());
        }
        let copy = create_with_ports(&root, &source, base, name, now_ms(), settings.ports)
            .map_err(|e| e.to_string())?;
        let handle = self.clone();
        prepare::start(
            &copy,
            settings,
            now_ms(),
            Box::new(move || handle.notify_change()),
        );
        self.notify_change();
        Ok(copy)
    }

    /// What the project's files ask of its copies ([`config`]).
    pub fn copy_settings(
        &self,
        repository: &Path,
    ) -> std::result::Result<config::CopySettings, config::SettingsError> {
        let personal = personal_folder(&crate::paths::copies_dir(), repository);
        config::read(repository, personal.as_deref())
    }

    /// The file of `repository`'s settings to edit, `personal` or the project's, made from
    /// [`config::template`] when it is not there yet. On the user's click.
    pub fn copy_settings_file(
        &self,
        repository: &Path,
        personal: bool,
    ) -> std::result::Result<PathBuf, String> {
        if repository_root(repository).as_deref() != Some(repository) {
            return Err(IsolationError::NotARepository(folder_name(repository)).to_string());
        }
        let file = if personal {
            let _alone = one_at_a_time();
            project_folder(&crate::paths::copies_dir(), repository)
                .map_err(|e| e.to_string())?
                .join(config::PERSONAL_FILE)
        } else {
            repository.join(config::PROJECT_FILE)
        };
        if !file.exists() {
            let failed = |e: std::io::Error| IsolationError::Folder(e.to_string()).to_string();
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(failed)?;
            }
            std::fs::write(&file, config::template(repository, personal)).map_err(failed)?;
            // The install command Mirador wrote there, on the user's click, is not asked about.
            if !personal && let Ok(Some((commands, _))) = self.copy_commands_to_confirm(repository)
            {
                self.confirm_copy_commands(repository, &commands)?;
            }
        }
        Ok(file)
    }

    /// The commands a file of `repository` asks its copies to run, while the user has not
    /// confirmed them as they are (first time, or changed since): with the file they come
    /// from. `None`: nothing to ask.
    pub fn copy_commands_to_confirm(
        &self,
        repository: &Path,
    ) -> std::result::Result<Option<(config::ProjectCommands, PathBuf)>, config::SettingsError>
    {
        let settings = self.copy_settings(repository)?;
        Ok(commands_to_confirm(
            &crate::paths::copies_dir(),
            repository,
            &settings,
        ))
    }

    /// « Lancer les commandes » : the commands the user read for `repository`, remembered in its
    /// folder of copies. A copy runs them from then on, until they change. On the user's click.
    pub fn confirm_copy_commands(
        &self,
        repository: &Path,
        commands: &config::ProjectCommands,
    ) -> std::result::Result<(), String> {
        if repository_root(repository).as_deref() != Some(repository) {
            return Err(IsolationError::NotARepository(folder_name(repository)).to_string());
        }
        let _alone = one_at_a_time();
        let folder =
            project_folder(&crate::paths::copies_dir(), repository).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(commands).map_err(|e| e.to_string())?;
        std::fs::write(folder.join(CONFIRMED_FILE), text)
            .map_err(|e| IsolationError::Folder(e.to_string()).to_string())
    }

    /// Why a new task in this workspace starts in a copy unless the user says otherwise. `None`:
    /// it starts in the project; always for a project that is no git repository, or whose
    /// settings want none. `mode`: the permission mode picked for the task.
    pub fn copy_by_default(
        &self,
        workspace_id: i64,
        mode: Option<PermissionMode>,
    ) -> Option<CopyReason> {
        let folders = self.folders_of(workspace_id).ok()?;
        let repository = folders.iter().find_map(|folder| repository_root(folder))?;
        let settings = self.copy_settings(&repository).ok()?;
        match settings.by_default {
            config::ByDefault::Never => None,
            config::ByDefault::Always => Some(CopyReason::Project),
            config::ByDefault::Busy if mode == Some(PermissionMode::FullAccess) => {
                Some(CopyReason::FullAccess)
            }
            config::ByDefault::Busy => self
                .snapshot()
                .is_ok_and(|snapshot| {
                    snapshot.sessions.iter().any(|session| {
                        matches!(session.state, SessionState::Running | SessionState::Waiting)
                            && folders.iter().any(|folder| session.cwd.starts_with(folder))
                            && self.copy_holding(&session.cwd).is_none()
                    })
                })
                .then_some(CopyReason::Busy),
        }
    }

    /// Waits for the copy in `folder` to be ready: `Ok` with it then, the sentence of what
    /// failed otherwise. Off the main thread: an install can take minutes.
    pub fn wait_for_copy(&self, folder: &Path) -> std::result::Result<IsolatedCopy, String> {
        let copy = self.known_copy(folder)?;
        prepare::wait(&copy)?;
        self.known_copy(folder)
    }

    /// Where the preparation of the copy in `folder` stands.
    pub fn copy_preparation(&self, folder: &Path) -> std::result::Result<prepare::Status, String> {
        Ok(prepare::status(&self.known_copy(folder)?))
    }

    /// « Annuler » while a copy is prepared: the command under way is stopped.
    pub fn cancel_copy_preparation(&self, folder: &Path) {
        prepare::cancel(folder);
    }

    /// « Préparer à nouveau » : the files, then the project's commands, as at its making. On
    /// the user's click.
    pub fn prepare_copy_again(&self, folder: &Path) -> std::result::Result<(), String> {
        let copy = self.known_copy(folder)?;
        if !copy.folder.is_dir() {
            return Err(IsolationError::FolderMissing.to_string());
        }
        if matches!(
            prepare::status(&copy),
            prepare::Status::Running { .. } | prepare::Status::RunningElsewhere
        ) {
            return Ok(());
        }
        let settings = self
            .copy_settings(&copy.repository)
            .map_err(|e| e.to_string())?;
        if commands_to_confirm(&crate::paths::copies_dir(), &copy.repository, &settings).is_some() {
            return Err(IsolationError::CommandsNotConfirmed.to_string());
        }
        let handle = self.clone();
        prepare::start(
            &copy,
            settings,
            now_ms(),
            Box::new(move || handle.notify_change()),
        );
        self.notify_change();
        Ok(())
    }

    /// Mirador quits: the preparations under way stop, and their copies say so.
    pub fn stop_copy_preparations(&self) {
        prepare::stop_all();
    }

    /// What a session started in `folder` is given when `folder` is in a copy: its ports
    /// (`PORT`) and where it is ([`prepare::environment`]).
    pub fn copy_environment(&self, folder: &Path) -> Vec<(String, String)> {
        copy_environment(folder)
    }

    /// « Intégrer » : see [`integrate`]. On the user's click, off the main thread.
    pub fn integrate_copy(&self, folder: &Path) -> std::result::Result<Integrated, String> {
        let copy = self.known_copy(folder)?;
        if is_at_work(&self.snapshot()?.sessions, &copy) {
            return Err(IsolationError::SessionAtWork.to_string());
        }
        if publish::is_running(folder) {
            return Err(IsolationError::Publishing.to_string());
        }
        let integrated = integrate(&copy).map_err(|e| e.to_string())?;
        self.notify_change();
        Ok(integrated)
    }

    /// « Supprimer » : its preparation stops, its terminals close, its `teardown` runs (unless
    /// `skip_teardown`, the user's « Supprimer sans le script de fin » after it failed), then see
    /// [`remove`]. Never a folder outside Mirador's copies. On the user's click, off the main
    /// thread.
    pub fn remove_copy(
        &self,
        folder: &Path,
        accepted: Option<Loss>,
        skip_teardown: bool,
    ) -> std::result::Result<Removed, String> {
        let copy = self.known_copy(folder)?;
        let root =
            crate::paths::canonical(crate::paths::copies_dir()).map_err(|e| e.to_string())?;
        if !copy.folder.starts_with(&root) || copy.folder == root {
            return Err(tr!("Copie introuvable.").to_string());
        }
        let sessions = self.snapshot()?.sessions;
        if is_at_work(&sessions, &copy) {
            return Err(IsolationError::SessionAtWork.to_string());
        }
        let open_here = sessions
            .iter()
            .any(|s| copy.contains(&s.cwd) && self.hosted().is_running(&s.session_id));
        if open_here {
            return Err(IsolationError::SessionOpen.to_string());
        }
        if publish::is_running(folder) {
            return Err(IsolationError::Publishing.to_string());
        }
        prepare::cancel_and_wait(&copy);
        // What would be lost is asked first: nothing stops, and the teardown never runs, for a
        // copy then kept.
        let loss = loss(&copy).map_err(|e| e.to_string())?;
        if !loss.is_empty() && accepted != Some(loss) {
            return Err(IsolationError::WouldLose(loss, copy.base.clone()).to_string());
        }
        let stopped = self.commands_running_in(&copy.folder);
        self.terminals()
            .close_in(&copy.folder, crate::terminals::CLOSE_GRACE)
            .map_err(|e| e.to_string())?;
        if !skip_teardown && !copy.torn_down && !copy.teardown.is_empty() {
            let done = prepare::teardown(&copy);
            update_record(&copy.folder, |record| {
                record.torn_down = done.is_ok();
                record.teardown_failed = done.clone().err();
            });
            if let Err(reason) = done {
                self.notify_change();
                return Err(IsolationError::TeardownFailed(reason).to_string());
            }
        }
        let removed = remove(&copy, accepted).map_err(|e| e.to_string())?;
        self.notify_change();
        Ok(Removed { stopped, ..removed })
    }

    /// The copy a session works in, whatever the state of the session.
    pub fn copy_of_session(&self, session_id: &str) -> Option<IsolatedCopy> {
        self.copy_holding(&self.session_folder(session_id)?)
    }

    /// The copy whose branch a pull request comes from; `None` for a branch made elsewhere. Runs
    /// git: off the main thread.
    pub fn copy_of_pull_request(&self, pull_request: &PullRequest) -> Option<IsolatedCopy> {
        self.isolated_copies().into_iter().find(|copy| {
            publish::is_branch_of(copy, &pull_request.repository, &pull_request.branch)
        })
    }

    /// What the copy changes since it left its base branch ([`publish::changes`]). Off the main
    /// thread.
    pub fn copy_changes(&self, folder: &Path) -> std::result::Result<publish::CopyChanges, String> {
        publish::changes(&self.known_copy(folder)?).map_err(|e| e.to_string())
    }

    /// Where the copy stands on its way to GitHub, without asking the network. Off the main
    /// thread.
    pub fn copy_publication(
        &self,
        folder: &Path,
    ) -> std::result::Result<publish::Publication, String> {
        let copy = self.known_copy(folder)?;
        let at_work = is_at_work(&self.snapshot()?.sessions, &copy);
        publish::publication(&copy)
            .map(|now| publish::Publication { at_work, ..now })
            .map_err(|e| e.to_string())
    }

    /// The last pull request of the copy's branch, open or not; `None` when it has none. Asks
    /// GitHub: off the main thread.
    pub fn copy_pull_request(
        &self,
        folder: &Path,
    ) -> std::result::Result<Option<BranchPullRequest>, String> {
        let now = self.copy_publication(folder)?;
        match (now.github, now.branch) {
            (Some(repository), Some(branch)) => pull_requests::of_branch(&repository, &branch),
            _ => Ok(None),
        }
    }

    /// « Committer », « Pousser », « Ouvrir la pull request » : see [`publish::publish`]. On the
    /// user's click, off the main thread (a hook may take minutes).
    pub fn publish_copy(
        &self,
        folder: &Path,
        request: &publish::PublishRequest,
    ) -> std::result::Result<Option<String>, String> {
        let copy = self.known_copy(folder)?;
        // What the agent is writing would go half done.
        if is_at_work(&self.snapshot()?.sessions, &copy) {
            return Err(IsolationError::SessionAtWork.to_string());
        }
        let gh = request
            .pull_request
            .is_some()
            .then(pull_requests::program)
            .flatten();
        let published = publish::publish(&copy, request, gh.as_deref());
        self.notify_change();
        published
    }

    /// « Supprimer la copie », once its pull request is merged: nothing is lost then, though its
    /// base branch here does not have the commits yet. Checked with GitHub again, on the user's
    /// click, off the main thread.
    pub fn remove_merged_copy(&self, folder: &Path) -> std::result::Result<Removed, String> {
        let copy = self.known_copy(folder)?;
        let merged = self
            .copy_pull_request(folder)?
            .filter(|p| p.stage == pull_requests::Stage::Merged)
            .ok_or_else(|| IsolationError::NotAllMerged.to_string())?;
        let accepted = merged_loss(&copy, &merged.pull_request.head).map_err(|e| e.to_string())?;
        self.remove_copy(folder, Some(accepted), false)
    }

    fn known_copy(&self, folder: &Path) -> std::result::Result<IsolatedCopy, String> {
        self.isolated_copies()
            .into_iter()
            .find(|copy| copy.folder == folder)
            .ok_or_else(|| tr!("Copie introuvable.").to_string())
    }
}

/// What git says removing the copy would lose, all of it being in the commit `merged` that its
/// pull request merged; refused when the copy holds anything more.
fn merged_loss(copy: &IsolatedCopy, merged: &str) -> Result<Loss> {
    let loss = loss(copy)?;
    let mut tips = vec![branch_commit(&copy.repository, &copy.branch)];
    if copy.folder.is_dir() {
        let head = read(&copy.folder, &["rev-parse", "HEAD"])?;
        tips.push(Some(head.trim().to_string()));
    }
    let all_merged = tips.iter().flatten().all(|tip| tip == merged);
    if loss.uncommitted > 0 || !all_merged {
        return Err(IsolationError::NotAllMerged);
    }
    Ok(loss)
}

fn listed(copy: IsolatedCopy, sessions: &[Session]) -> ListedCopy {
    let state = state(&copy).and_then(|state| Ok((state, loss(&copy)?)));
    let cannot_integrate = match &state {
        Ok(_) if is_at_work(sessions, &copy) => Some(IsolationError::SessionAtWork),
        Ok((state, _)) if !state.folder_exists => Some(IsolationError::FolderMissing),
        Ok((state, _)) if !state.base_exists => {
            Some(IsolationError::UnknownBranch(copy.base.clone()))
        }
        Ok((state, _)) if state.uncommitted > 0 => {
            Some(IsolationError::CopyNotCommitted(state.uncommitted))
        }
        Ok((state, _)) if state.branch.is_none() => Some(IsolationError::CopyDetached),
        Ok((state, _)) if state.ahead == 0 => {
            Some(IsolationError::NothingToIntegrate(copy.base.clone()))
        }
        Ok(_) => None,
        Err(error) => Some(error.clone()),
    };
    ListedCopy {
        session: session_in(sessions, &copy).cloned(),
        state: state.map_err(|e| e.to_string()),
        cannot_integrate: cannot_integrate.map(|e| e.to_string()),
        copy,
        running: Vec::new(),
    }
}

/// Whether `folder` is where Mirador keeps its copies, by its path alone.
pub fn is_in_copies(folder: &Path) -> bool {
    folder.starts_with(crate::paths::copies_dir())
}

#[cfg(test)]
mod tests;
