//! From a copy to its pull request. What its branch changes, as git has it: a script's or another
//! agent's changes show too, where the conversation only knows the agent's own. Then the commit,
//! the push and the pull request (GitHub's `gh`), each only because the user clicked on it, with
//! their own configuration and hooks, what they say being shown as it comes.
//!
//! Never forced, and never on the branch the copy starts from.

use super::prepare::{self, without_escapes};
use super::{
    IsolatedCopy, IsolationError, READ_TIMEOUT, Result, branch_commit, branch_ref, folder_name,
    is_merging, read, status,
};
use crate::pull_requests;
use crate::review_sheet::ReviewedFile;
use crate::util::truncate;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

/// Lines of a file shown; the rest is counted.
const FILE_LINES: usize = 3_000;
/// Files shown: past this, something that should be ignored is not.
const MAX_FILES: usize = 400;
/// A new file longer than this is not read.
const MAX_NEW_FILE_BYTES: u64 = 1_000_000;
/// A hook may run the project's whole tests.
const PUBLISH_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Lines of output kept to show.
const MAX_OUTPUT_LINES: usize = 400;
const MAX_OUTPUT_LINE_CHARS: usize = 400;

// MARK: - What the copy changes

/// What a copy changes since it left its base branch, committed or not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CopyChanges {
    pub files: Vec<ReviewedFile>,
    /// Files not in `files`: too many.
    pub more: usize,
}

/// The changes of the copy since the commit it shares with its base branch: what a pull request
/// would show, with the files not committed yet.
pub fn changes(copy: &IsolatedCopy) -> Result<CopyChanges> {
    if !copy.folder.is_dir() {
        return Err(IsolationError::FolderMissing);
    }
    if branch_commit(&copy.repository, &copy.base).is_none() {
        return Err(IsolationError::UnknownBranch(copy.base.clone()));
    }
    let start = read(
        &copy.folder,
        &["merge-base", &branch_ref(&copy.base), "HEAD"],
    )?;
    let start = start.trim();
    // The user's own settings for `git diff` must not change what is read here.
    let common = [
        "-c",
        "core.quotepath=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--find-renames",
        "--submodule=short",
    ];
    let with = |more: &[&'static str]| {
        let mut args: Vec<&str> = common.to_vec();
        args.extend(more);
        args.extend([start, "--"]);
        read(&copy.folder, &args)
    };
    let counts = parse_counts(&with(&["--numstat", "-z"])?);
    let patches = with(&["--patch", "--unified=3"])?;
    let patches = parse_patches(&patches);
    // Git gives both in the same order; should they differ, the lines are left out.
    let matched = patches.len() == counts.len();
    let mut files: Vec<ReviewedFile> = counts
        .into_iter()
        .enumerate()
        .map(|(index, count)| tracked_file(copy, count, matched.then(|| &patches[index])))
        .collect();
    let new = read(
        &copy.folder,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?;
    let new: Vec<&str> = new.split('\0').filter(|path| !path.is_empty()).collect();
    let total = files.len() + new.len();
    let room = MAX_FILES.saturating_sub(files.len());
    files.extend(new.into_iter().take(room).map(|path| new_file(copy, path)));
    files.truncate(MAX_FILES);
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(CopyChanges {
        more: total - files.len(),
        files,
    })
}

/// A line of `git diff --numstat -z`.
#[derive(Debug, PartialEq, Eq)]
struct Count {
    /// `None` for a binary file.
    lines: Option<(u32, u32)>,
    path: String,
    /// Where it was before, when it moved.
    from: Option<String>,
}

fn parse_counts(text: &str) -> Vec<Count> {
    let mut counts = Vec::new();
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        let mut fields = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let lines = added.parse().ok().zip(removed.parse().ok());
        // Moved: the two paths follow, each on its own.
        let (from, path) = if path.is_empty() {
            match (entries.next(), entries.next()) {
                (Some(from), Some(to)) => (Some(from.to_string()), to.to_string()),
                _ => break,
            }
        } else {
            (None, path.to_string())
        };
        counts.push(Count { lines, path, from });
    }
    counts
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Patch {
    created: bool,
    deleted: bool,
    lines: Vec<String>,
}

/// The files of a patch, in its order. A line of a file always starts with `+`, `-` or a space:
/// `diff --git` at the start of a line is git's own.
fn parse_patches(text: &str) -> Vec<Patch> {
    let mut patches: Vec<Patch> = Vec::new();
    let mut in_hunk = false;
    for line in text.split('\n') {
        if line.starts_with("diff --git ") {
            patches.push(Patch::default());
            in_hunk = false;
            continue;
        }
        let Some(patch) = patches.last_mut() else {
            continue;
        };
        if line.starts_with("@@ ") {
            in_hunk = true;
        } else if !in_hunk {
            patch.created |= line.starts_with("new file mode ");
            patch.deleted |= line.starts_with("deleted file mode ");
            continue;
        } else if !line.starts_with(['+', '-', ' ']) {
            // « \ No newline at end of file », the end of the text.
            continue;
        }
        patch.lines.push(line.trim_end_matches('\r').to_string());
    }
    patches
}

fn tracked_file(copy: &IsolatedCopy, count: Count, patch: Option<&Patch>) -> ReviewedFile {
    let (added, removed) = count.lines.unwrap_or_default();
    let (created, deleted) = patch.map_or((false, false), |p| (p.created, p.deleted));
    let mut lines = patch.map(|p| p.lines.clone()).unwrap_or_default();
    let partial = count.lines.is_none()
        || patch.is_none()
        || lines.len() > FILE_LINES
        || (lines.is_empty() && added + removed > 0);
    lines.truncate(FILE_LINES);
    ReviewedFile {
        label: match (&count.from, created, deleted) {
            (Some(from), ..) => tr!("Déplacé depuis {0}", from),
            (None, true, _) => tr!("Créé").to_string(),
            (None, _, true) => tr!("Supprimé").to_string(),
            _ => tr!("Modifié").to_string(),
        },
        path: copy.folder.join(&count.path).to_string_lossy().into_owned(),
        name: count.path,
        created,
        deleted,
        added,
        removed,
        lines,
        partial,
    }
}

/// A file git does not follow yet, all of it added.
fn new_file(copy: &IsolatedCopy, name: &str) -> ReviewedFile {
    let path = copy.folder.join(name);
    let text = std::fs::symlink_metadata(&path)
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= MAX_NEW_FILE_BYTES)
        .and_then(|_| std::fs::read(&path).ok())
        .filter(|bytes| !bytes.contains(&0))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let count = text.as_ref().map_or(0, |text| text.lines().count());
    let mut lines = Vec::new();
    if let Some(text) = text.as_ref().filter(|_| count > 0) {
        lines.push(format!("@@ -0,0 +1,{count} @@"));
        lines.extend(text.lines().take(FILE_LINES).map(|line| format!("+{line}")));
    }
    ReviewedFile {
        name: name.to_string(),
        path: path.to_string_lossy().into_owned(),
        created: true,
        deleted: false,
        label: tr!("Créé").to_string(),
        added: count as u32,
        removed: 0,
        lines,
        partial: text.is_none() || count > FILE_LINES,
    }
}

// MARK: - Where it stands

/// What is left between the copy and GitHub, as git knows it without asking the network.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Publication {
    /// The branch checked out in the copy; `None` when there is none.
    pub branch: Option<String>,
    pub base: String,
    /// The commit checked out in the copy.
    pub head: String,
    /// Files changed or new, not committed.
    pub uncommitted: usize,
    /// Commits the base branch does not have.
    pub commits: usize,
    /// Those the remote branch does not have, as of the last push.
    pub unpushed: usize,
    /// `origin`, or the branch's own; `None` when the repository has no remote.
    pub remote: Option<String>,
    /// `owner/name`, when that remote is on GitHub.
    pub github: Option<String>,
    /// Commits of the base branch that its remote does not have: a pull request would show them
    /// as the task's.
    pub base_unpushed: usize,
    /// New files whose name says they hold a secret: a commit would take them.
    pub secrets: Vec<String>,
    /// A session works or waits in the copy: nothing goes until its turn is over. Told by
    /// [`crate::server::ServerHandle::copy_publication`].
    pub at_work: bool,
}

pub fn publication(copy: &IsolatedCopy) -> Result<Publication> {
    if !copy.folder.is_dir() {
        return Err(IsolationError::FolderMissing);
    }
    let now = status(&copy.folder)?;
    let count = |range: &str| -> usize {
        read(&copy.folder, &["rev-list", "--count", range])
            .ok()
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or(0)
    };
    let commits = count(&format!("{}..HEAD", branch_ref(&copy.base)));
    let remote = remote_of(&copy.folder, now.branch.as_deref());
    let tracked = |branch: &str| {
        let reference = format!("refs/remotes/{}/{branch}", remote.as_deref()?);
        read(
            &copy.folder,
            &["rev-parse", "--verify", "--quiet", &reference],
        )
        .ok()
        .map(|_| reference)
    };
    let unpushed = match now.branch.as_deref().and_then(&tracked) {
        Some(reference) => count(&format!("{reference}..HEAD")),
        None => commits,
    };
    let base_unpushed = tracked(&copy.base).map_or(0, |reference| {
        read(
            &copy.folder,
            &["merge-base", &branch_ref(&copy.base), "HEAD"],
        )
        .map_or(0, |start| count(&format!("{reference}..{}", start.trim())))
    });
    let secrets = read(
        &copy.folder,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?
    .split('\0')
    .filter(|path| holds_a_secret(path))
    .map(str::to_string)
    .collect();
    Ok(Publication {
        github: remote
            .as_ref()
            .and_then(|remote| read(&copy.folder, &["remote", "get-url", remote]).ok())
            .and_then(|address| pull_requests::repository_of_remote(&address)),
        branch: now.branch,
        base: copy.base.clone(),
        head: read(&copy.folder, &["rev-parse", "HEAD"])?
            .trim()
            .to_string(),
        uncommitted: now.changed + now.untracked,
        commits,
        unpushed,
        remote,
        base_unpushed,
        secrets,
        at_work: false,
    })
}

/// Whether the copy's branch is `branch` of `repository` (`owner/name` on GitHub).
pub fn is_branch_of(copy: &IsolatedCopy, repository: &str, branch: &str) -> bool {
    copy.branch == branch
        && publication(copy).is_ok_and(|now| {
            now.branch.as_deref() == Some(branch)
                && now
                    .github
                    .is_some_and(|github| github.eq_ignore_ascii_case(repository))
        })
}

/// Where the branch is pushed: where the user's configuration says, `origin`, else the only one.
fn remote_of(folder: &Path, branch: Option<&str>) -> Option<String> {
    let known = read(folder, &["remote"]).ok()?;
    let known: Vec<&str> = known.lines().collect();
    let configured = |key: &str| {
        let value = read(folder, &["config", "--get", key]).ok()?;
        let value = value.trim().to_string();
        known.contains(&value.as_str()).then_some(value)
    };
    branch
        .and_then(|branch| configured(&format!("branch.{branch}.pushRemote")))
        .or_else(|| configured("remote.pushDefault"))
        .or_else(|| known.contains(&"origin").then(|| "origin".to_string()))
        .or_else(|| (known.len() == 1).then(|| known[0].to_string()))
}

/// `.env`, a private key…: a name a commit should not take without the user seeing it.
fn holds_a_secret(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let is_example = ["example", "sample", "template", "dist"]
        .iter()
        .any(|word| name.contains(word));
    let is_key = [".pem", ".key", ".p12", ".pfx", ".keystore", ".jks"]
        .iter()
        .any(|end| name.ends_with(end));
    !is_example
        && (name == ".env"
            || name.starts_with(".env.")
            || is_key
            || [
                "id_rsa",
                "id_ed25519",
                "id_ecdsa",
                "credentials.json",
                ".netrc",
            ]
            .contains(&name.as_str()))
}

// MARK: - Publishing

/// What the user asked with one click.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishRequest {
    /// Commits everything that is not, under this message. `None`: no commit.
    pub commit: Option<String>,
    pub push: bool,
    /// After the push.
    pub pull_request: Option<PullRequestText>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PullRequestText {
    pub title: String,
    pub body: String,
    pub draft: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Commit,
    Push,
    PullRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Waiting,
    Running,
    Done,
    Failed,
}

/// A publication under way, or how the last one of this copy ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    pub steps: Vec<(Step, StepState)>,
    /// What git, the hooks and `gh` said, the last lines.
    pub output: Vec<String>,
    pub running: bool,
    /// Why it stopped.
    pub failure: Option<String>,
    /// The pull request's page, once open.
    pub url: Option<String>,
}

#[derive(Default)]
struct Run {
    progress: Mutex<Progress>,
    cancelled: std::sync::atomic::AtomicBool,
}

impl Run {
    fn lock(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn set(&self, step: Step, state: StepState) {
        for (known, now) in &mut self.lock().steps {
            if *known == step {
                *now = state;
            }
        }
    }

    fn say(&self, line: String) {
        let mut progress = self.lock();
        if progress.output.len() == MAX_OUTPUT_LINES {
            progress.output.remove(0);
        }
        progress.output.push(line);
    }
}

/// The last publication of each copy, by folder.
static RUNS: Mutex<Vec<(PathBuf, Arc<Run>)>> = Mutex::new(Vec::new());

fn runs() -> MutexGuard<'static, Vec<(PathBuf, Arc<Run>)>> {
    RUNS.lock().unwrap_or_else(|e| e.into_inner())
}

fn find(folder: &Path) -> Option<Arc<Run>> {
    runs()
        .iter()
        .find(|(known, _)| known == folder)
        .map(|(_, run)| run.clone())
}

pub fn progress(folder: &Path) -> Option<Progress> {
    Some(find(folder)?.lock().clone())
}

pub fn is_running(folder: &Path) -> bool {
    find(folder).is_some_and(|run| run.lock().running)
}

/// « Arrêter » : the command under way is stopped, what is done stays.
pub fn cancel(folder: &Path) {
    if let Some(run) = find(folder) {
        run.cancelled
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Commits, pushes, then opens the pull request: what `request` asks, in that order, stopping at
/// the first that fails. `gh`: GitHub's program. Returns the pull request's page when one was
/// opened. On the user's click, off the main thread.
pub fn publish(
    copy: &IsolatedCopy,
    request: &PublishRequest,
    gh: Option<&Path>,
) -> std::result::Result<Option<String>, String> {
    let run = Arc::new(Run::default());
    {
        let mut runs = runs();
        if let Some(at) = runs.iter().position(|(folder, _)| *folder == copy.folder) {
            if runs[at].1.lock().running {
                return Err(tr!("Une publication est déjà en cours dans cette copie.").to_string());
            }
            runs.remove(at);
        }
        let mut progress = run.lock();
        progress.running = true;
        progress.steps = [
            (Step::Commit, request.commit.is_some()),
            (Step::Push, request.push || request.pull_request.is_some()),
            (Step::PullRequest, request.pull_request.is_some()),
        ]
        .into_iter()
        .filter(|(_, asked)| *asked)
        .map(|(step, _)| (step, StepState::Waiting))
        .collect();
        drop(progress);
        runs.push((copy.folder.clone(), run.clone()));
    }
    let done = steps(copy, request, gh, &run);
    let mut progress = run.lock();
    progress.running = false;
    match &done {
        Ok(url) => progress.url = url.clone(),
        Err(reason) => {
            progress.failure = Some(reason.clone());
            for (_, state) in &mut progress.steps {
                if *state == StepState::Running {
                    *state = StepState::Failed;
                }
            }
        }
    }
    drop(progress);
    done
}

fn steps(
    copy: &IsolatedCopy,
    request: &PublishRequest,
    gh: Option<&Path>,
    run: &Run,
) -> std::result::Result<Option<String>, String> {
    let now = publication(copy).map_err(|e| e.to_string())?;
    let branch = now.branch.clone().ok_or_else(|| {
        tr!("La copie n’est sur aucune branche : rien ne peut être publié.").to_string()
    })?;
    // Its own branch, or another one the agent made: never the one it starts from.
    if branch == copy.base {
        return Err(tr!(
            "La copie est sur {0}, sa branche de départ : Mirador ne publie que la branche d’une tâche.",
            branch
        ));
    }
    if is_merging(&copy.folder) {
        return Err(IsolationError::AlreadyMerging(folder_name(&copy.folder)).to_string());
    }
    let pushes = request.push || request.pull_request.is_some();
    let remote = match &now.remote {
        Some(remote) => remote.clone(),
        None if pushes => {
            return Err(tr!("Ce dépôt n’a pas de dépôt distant où pousser.").to_string());
        }
        None => String::new(),
    };
    // Everything that can fail is checked before the first command.
    let opens = match &request.pull_request {
        None => None,
        Some(text) => {
            let repository = now.github.clone().ok_or_else(|| {
                tr!("Le dépôt distant n’est pas sur GitHub : la pull request est à ouvrir sur son site.")
                    .to_string()
            })?;
            let gh = gh.ok_or_else(|| {
                tr!("Pour ouvrir une pull request, installe l’outil gh de GitHub et connecte-le avec « gh auth login ».")
                    .to_string()
            })?;
            if text.title.trim().is_empty() {
                return Err(tr!("Il manque le titre de la pull request.").to_string());
            }
            Some((text, repository, gh))
        }
    };
    if let Some(message) = &request.commit {
        if message.trim().is_empty() {
            return Err(tr!("Il manque le message du commit.").to_string());
        }
        if now.uncommitted == 0 {
            return Err(tr!("Il n’y a rien à commiter.").to_string());
        }
    } else if pushes && now.commits == 0 {
        return Err(tr!("Aucun commit à publier sur {0}.", branch));
    }

    let deadline = Instant::now() + PUBLISH_TIMEOUT;
    let env = prepare::command_environment(copy);
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command
            .args(["-c", "core.fsmonitor=false"])
            .args(args)
            .env_clear()
            .envs(env.iter().map(|(k, v)| (k, v)))
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "true")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .current_dir(&copy.folder);
        command
    };
    if let Some(message) = &request.commit {
        run.set(Step::Commit, StepState::Running);
        execute(git(&["add", "--all"]), None, run, deadline)?;
        execute(
            git(&["commit", "--file=-"]),
            Some(message.trim()),
            run,
            deadline,
        )?;
        run.set(Step::Commit, StepState::Done);
    }
    if pushes {
        run.set(Step::Push, StepState::Running);
        let reference = branch_ref(&branch);
        execute(
            git(&[
                "push",
                "--set-upstream",
                &remote,
                &format!("{reference}:{reference}"),
            ]),
            None,
            run,
            deadline,
        )?;
        run.set(Step::Push, StepState::Done);
    }
    let Some((text, repository, gh)) = opens else {
        return Ok(None);
    };
    run.set(Step::PullRequest, StepState::Running);
    let mut command = Command::new(gh);
    command
        .args(["pr", "create", "--repo", &repository])
        .args(["--base", &copy.base, "--head", &branch])
        .args(["--title", text.title.trim(), "--body-file", "-"])
        .args(text.draft.then_some("--draft"))
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .current_dir(&copy.folder);
    let said = execute(command, Some(text.body.trim()), run, deadline)?;
    run.set(Step::PullRequest, StepState::Done);
    Ok(said
        .iter()
        .rev()
        .map(|line| line.trim())
        .find(|line| line.starts_with("https://") && line.contains("/pull/"))
        .map(str::to_string))
}

/// Runs `command`, what it says going to `run` line by line; its lines once it succeeded, else
/// why it did not.
fn execute(
    mut command: Command,
    input: Option<&str>,
    run: &Run,
    deadline: Instant,
) -> std::result::Result<Vec<String>, String> {
    command
        .stdin(match input {
            Some(_) => Stdio::piped(),
            None => Stdio::null(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own group: stopping it stops its hooks.
        command.process_group(0);
    }
    let name = command.get_program().to_string_lossy().into_owned();
    let name = name.rsplit(['/', '\\']).next().unwrap_or(&name).to_string();
    let mut child = command
        .spawn()
        .map_err(|e| tr!("« {0} » n'a pas pu démarrer : {1}", name, e))?;
    if let (Some(mut pipe), Some(input)) = (child.stdin.take(), input) {
        let input = input.to_string();
        // Aside: a long text would wait for a program that is still writing.
        std::thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
            let _ = pipe.write_all(b"\n");
        });
    }
    let (sender, lines) = mpsc::channel::<String>();
    let pipes = [
        child.stdout.take().map(Pipe::Out),
        child.stderr.take().map(Pipe::Err),
    ];
    for pipe in pipes.into_iter().flatten() {
        let sender = sender.clone();
        std::thread::spawn(move || each_line(pipe, |line| drop(sender.send(line))));
    }
    drop(sender);
    let mut said = Vec::new();
    let mut keep = |line: String| {
        run.say(line.clone());
        said.push(line);
    };
    let status = loop {
        while let Ok(line) = lines.try_recv() {
            keep(line);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if run.is_cancelled() || Instant::now() >= deadline {
            prepare::stop(&mut child);
            return Err(if run.is_cancelled() {
                tr!("Arrêté.").to_string()
            } else {
                tr!("« {0} » n'a pas fini à temps : il a été arrêté.", name)
            });
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    // What a hook left running may hold the pipes: not waited for longer.
    let rest = Instant::now() + READ_TIMEOUT / 5;
    while let Ok(line) = lines.recv_timeout(rest.saturating_duration_since(Instant::now())) {
        keep(line);
    }
    if status.is_some_and(|status| status.success()) {
        return Ok(said);
    }
    Err(reason(&said)
        .map(|line| tr!("« {0} » a échoué : {1}", name, truncate(line, 200)))
        .unwrap_or_else(|| tr!("« {0} » a échoué.", name)))
}

/// The line that says why, among all a failed command wrote.
fn reason(said: &[String]) -> Option<&str> {
    let lines = || {
        said.iter()
            .map(|line| line.trim())
            .filter(|l| !l.is_empty())
    };
    lines()
        .find_map(|line| {
            line.strip_prefix("fatal: ")
                .or_else(|| line.strip_prefix("error: "))
        })
        .or_else(|| lines().find(|line| line.starts_with("! [")))
        .or_else(|| lines().next_back())
}

enum Pipe {
    Out(ChildStdout),
    Err(ChildStderr),
}

/// Each line a terminal would end up showing: after its last `\r`, without colors.
fn each_line(pipe: Pipe, mut take: impl FnMut(String)) {
    let mut reader: Box<dyn Read> = match pipe {
        Pipe::Out(pipe) => Box::new(pipe),
        Pipe::Err(pipe) => Box::new(pipe),
    };
    let mut give = |line: &[u8]| {
        let text = String::from_utf8_lossy(line);
        let text = text.trim_end_matches('\r');
        let shown = without_escapes(text.rsplit('\r').next().unwrap_or_default());
        take(truncate(shown.trim_end(), MAX_OUTPUT_LINE_CHARS));
    };
    let mut current = Vec::new();
    let mut buffer = [0u8; 4096];
    while let Ok(read @ 1..) = reader.read(&mut buffer) {
        for &byte in &buffer[..read] {
            if byte == b'\n' {
                give(&current);
                current.clear();
            } else {
                current.push(byte);
            }
        }
    }
    if !current.is_empty() {
        give(&current);
    }
}

// MARK: - The text, by the session's agent

/// The commit's message and the pull request's text, as the session's agent proposes them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProposedText {
    pub commit: String,
    pub title: String,
    pub body: String,
}

const COMMIT_TAG: &str = "commit";
const TITLE_TAG: &str = "pull-request-title";
const BODY_TAG: &str = "pull-request-body";

/// « Demander à l'agent » : the message the user's click sends into the conversation.
pub fn text_request(base: &str) -> String {
    let block = format!(
        "```\n<{COMMIT_TAG}>\n…\n</{COMMIT_TAG}>\n<{TITLE_TAG}>…</{TITLE_TAG}>\n<{BODY_TAG}>\n…\n</{BODY_TAG}>\n```"
    );
    tr!(
        "Propose le texte pour publier ce travail : le message du commit, puis le titre et la description d’une pull request vers `{0}`. Suis les conventions de ce dépôt (langue et style des derniers commits). Ne modifie aucun fichier, ne commite et ne pousse rien. Réponds seulement avec ce bloc, rempli :\n\n{1}",
        base,
        block
    )
}

/// Whether a message of the conversation is one of [`text_request`]'s, in any language.
pub fn is_text_request(message: &str) -> bool {
    [COMMIT_TAG, TITLE_TAG, BODY_TAG]
        .iter()
        .all(|tag| message.contains(&format!("<{tag}>")))
}

/// The text in the agent's answer; `None` when it did not write the block.
pub fn proposed_text(answer: &str) -> Option<ProposedText> {
    let between = |tag: &str| {
        let (_, rest) = answer.split_once(&format!("<{tag}>"))?;
        let (text, _) = rest.split_once(&format!("</{tag}>"))?;
        let text = text.trim();
        (!text.is_empty() && text != "…").then(|| text.to_string())
    };
    let text = ProposedText {
        commit: between(COMMIT_TAG).unwrap_or_default(),
        title: between(TITLE_TAG).unwrap_or_default(),
        body: between(BODY_TAG).unwrap_or_default(),
    };
    (!text.commit.is_empty() || !text.title.is_empty()).then_some(text)
}

#[cfg(all(test, not(windows)))]
#[path = "publish_tests.rs"]
mod tests;
