//! A copy made ready to work in, then its cleanup. Once made, a copy takes from the project
//! the files git ignores that its settings name ([`super::config`]), then runs the project's
//! commands (`setup`), in a thread of Mirador's: the session's request waits for their end
//! ([`wait`]). Before the copy goes, its `teardown` commands run. What they say goes into the
//! copy's log, beside its record (`<task>.log`), outside the copy.
//!
//! Each starts on the user's click (the launch, « Préparer à nouveau », « Supprimer »). Mirador
//! never deletes anything here: the commands are the project's own.

use super::config::{self, CopySettings};
use super::{IsolatedCopy, folder_name, update_record};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The project's commands, all together, before they are stopped: an install can be long.
const SETUP_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const TEARDOWN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Between the polite request to stop and the hard way.
const STOP_GRACE: Duration = Duration::from_secs(3);
/// What a command left running in the background may hold its output: not waited for longer.
const OUTPUT_WAIT: Duration = Duration::from_secs(2);
/// Longest line kept to show.
const MAX_LINE_CHARS: usize = 200;

/// Where a copy's preparation stands, as its record keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Preparation {
    /// Run by the Mirador whose process is `owner`.
    Running {
        started_at: i64,
        owner: u32,
    },
    Ready {
        at: i64,
    },
    Failed {
        at: i64,
        reason: String,
    },
    /// Stopped before its end: cancelled, or Mirador quit.
    Stopped {
        at: i64,
    },
}

/// Where it stands now, for the screens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Done, or nothing to do (a copy made before preparations).
    Ready,
    /// `step`: the command running (« pnpm install »), or the files being copied; `last_line`:
    /// what it said last.
    Running {
        step: String,
        last_line: String,
    },
    /// The other Mirador (the released one, the development one) runs it.
    RunningElsewhere,
    Failed(String),
    Stopped,
}

/// Why a preparation did not end well.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Failure {
    Failed(String),
    Stopped,
}

impl Failure {
    /// What failed, on its own: « « pnpm install » a échoué (code 1). ».
    fn reason(&self) -> String {
        match self {
            Self::Failed(reason) => reason.clone(),
            Self::Stopped => tr!("Arrêté.").to_string(),
        }
    }

    /// The preparation's end, in a sentence of its own.
    fn sentence(&self) -> String {
        match self {
            Self::Failed(reason) => preparation_failed(reason),
            Self::Stopped => tr!("La préparation de la copie a été arrêtée.").to_string(),
        }
    }
}

fn preparation_failed(reason: &str) -> String {
    tr!("La préparation de la copie a échoué : {0}", reason)
}

/// A preparation under way in this Mirador.
#[derive(Default)]
struct Run {
    state: Mutex<RunState>,
    done: Condvar,
}

#[derive(Default)]
struct RunState {
    step: String,
    last_line: String,
    cancelled: bool,
    outcome: Option<Result<(), Failure>>,
}

impl Run {
    fn lock(&self) -> MutexGuard<'_, RunState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_cancelled(&self) -> bool {
        self.lock().cancelled
    }

    fn step(&self, step: &str) {
        let mut state = self.lock();
        state.step = step.to_string();
        state.last_line.clear();
    }
}

/// The preparations under way, by copy folder.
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

/// The copy's log: `<task>.log`, beside its record.
pub fn log_path(copy: &IsolatedCopy) -> PathBuf {
    copy.folder.with_extension("log")
}

/// What the copy's commands and its sessions are given: where the project and the copy are,
/// the task, the branches, and its ports.
pub fn environment(copy: &IsolatedCopy) -> Vec<(String, String)> {
    let mut env = vec![
        (
            "MIRADOR_PROJECT_PATH".to_string(),
            copy.repository.to_string_lossy().into_owned(),
        ),
        (
            "MIRADOR_COPY_PATH".to_string(),
            copy.folder.to_string_lossy().into_owned(),
        ),
        ("MIRADOR_TASK".to_string(), folder_name(&copy.folder)),
        ("MIRADOR_BRANCH".to_string(), copy.branch.clone()),
        ("MIRADOR_BASE_BRANCH".to_string(), copy.base.clone()),
    ];
    env.extend(copy.ports.iter().flat_map(|ports| ports.environment()));
    env
}

/// The commands' whole environment: the user's login one (as their terminal has it), the
/// copy's own over it, no colors.
pub(super) fn command_environment(copy: &IsolatedCopy) -> Vec<(String, String)> {
    let ours = environment(copy);
    let mut env: Vec<(String, String)> =
        crate::hosted::command::session_env(crate::hosted::login_env::login_environment())
            .into_iter()
            .filter(|(key, _)| {
                key != "TERM" && key != "COLORTERM" && !ours.iter().any(|(own, _)| own == key)
            })
            .collect();
    env.extend(ours);
    env.push(("TERM".into(), "dumb".into()));
    env.push(("NO_COLOR".into(), "1".into()));
    env
}

/// Starts the preparation of `copy` with `settings`, in a thread: its record says it runs, then
/// how it ended. `on_change` is called at its end. Nothing when one already runs.
pub fn start(
    copy: &IsolatedCopy,
    settings: CopySettings,
    now: i64,
    on_change: Box<dyn Fn() + Send>,
) {
    let run = {
        let mut runs = runs();
        if runs.iter().any(|(known, _)| *known == copy.folder) {
            return;
        }
        let run = Arc::new(Run::default());
        runs.push((copy.folder.clone(), run.clone()));
        run
    };
    run.step(tr!("Recopie des fichiers ignorés"));
    update_record(&copy.folder, |record| {
        record.preparation = Some(Preparation::Running {
            started_at: now,
            owner: std::process::id(),
        });
        // Confirmed with `setup`: the removal runs these, whatever the file says by then.
        record.teardown = settings.teardown.clone();
    });
    let copy = copy.clone();
    std::thread::spawn(move || {
        let outcome = prepare(&copy, &settings, &run);
        let at = crate::util::now_ms();
        let recorded = match &outcome {
            Ok(()) => Preparation::Ready { at },
            Err(Failure::Failed(reason)) => Preparation::Failed {
                at,
                reason: reason.clone(),
            },
            Err(Failure::Stopped) => Preparation::Stopped { at },
        };
        // Not brought back when the copy was removed meanwhile.
        update_record(&copy.folder, |record| record.preparation = Some(recorded));
        run.lock().outcome = Some(outcome);
        run.done.notify_all();
        runs().retain(|(_, known)| !Arc::ptr_eq(known, &run));
        on_change();
    });
}

/// Waits for the end of the copy's preparation: `Ok` once it is ready, the sentence that says
/// why otherwise.
pub fn wait(copy: &IsolatedCopy) -> Result<(), String> {
    if let Some(run) = find(&copy.folder) {
        let mut state = run.lock();
        while state.outcome.is_none() {
            state = run.done.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        return state
            .outcome
            .clone()
            .unwrap_or(Ok(()))
            .map_err(|failure| failure.sentence());
    }
    match status(copy) {
        Status::Ready => Ok(()),
        Status::Failed(reason) => Err(preparation_failed(&reason)),
        Status::Stopped => Err(Failure::Stopped.sentence()),
        Status::Running { .. } | Status::RunningElsewhere => Err(tr!(
            "Mirador Dev ou Mirador prépare déjà cette copie : attendre la fin de sa préparation."
        )
        .to_string()),
    }
}

/// Where the copy's preparation stands now.
pub fn status(copy: &IsolatedCopy) -> Status {
    if let Some(run) = find(&copy.folder) {
        let state = run.lock();
        match &state.outcome {
            None => {
                return Status::Running {
                    step: state.step.clone(),
                    last_line: state.last_line.clone(),
                };
            }
            Some(Ok(())) => return Status::Ready,
            Some(Err(Failure::Failed(reason))) => return Status::Failed(reason.clone()),
            Some(Err(Failure::Stopped)) => return Status::Stopped,
        }
    }
    match &copy.preparation {
        None | Some(Preparation::Ready { .. }) => Status::Ready,
        Some(Preparation::Failed { reason, .. }) => Status::Failed(reason.clone()),
        Some(Preparation::Stopped { .. }) => Status::Stopped,
        Some(Preparation::Running { owner, .. }) => {
            if *owner != std::process::id() && crate::live_sessions::is_alive(*owner) {
                Status::RunningElsewhere
            } else {
                // Its Mirador quit, or stopped, before the end.
                Status::Stopped
            }
        }
    }
}

/// Stops the copy's preparation, if one runs here: the command under way is asked to stop,
/// then stopped. Returns whether one ran.
pub fn cancel(folder: &Path) -> bool {
    let Some(run) = find(folder) else {
        return false;
    };
    run.lock().cancelled = true;
    true
}

/// Stops the copy's preparation and waits for it to have stopped.
pub fn cancel_and_wait(copy: &IsolatedCopy) {
    if cancel(&copy.folder) {
        let _ = wait(copy);
    }
}

/// Mirador quits: every preparation under way stops, and says so in its record.
pub fn stop_all() {
    let all: Vec<Arc<Run>> = runs().iter().map(|(_, run)| run.clone()).collect();
    for run in &all {
        run.lock().cancelled = true;
    }
    let deadline = Instant::now() + STOP_GRACE + OUTPUT_WAIT;
    for run in all {
        let mut state = run.lock();
        while state.outcome.is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = run
                .done
                .wait_timeout(state, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

/// Runs the copy's `teardown` commands, before it goes. `Err`: the sentence of the command that
/// failed; the copy is then kept.
pub fn teardown(copy: &IsolatedCopy) -> Result<(), String> {
    if copy.teardown.is_empty() || !copy.folder.is_dir() {
        return Ok(());
    }
    let mut log = Log::open(copy).map_err(|e| e.sentence())?;
    log.header(tr!("Nettoyage de la copie"));
    let run = Run::default();
    let deadline = Instant::now() + TEARDOWN_TIMEOUT;
    let env = command_environment(copy);
    for command in &copy.teardown {
        run.step(command);
        run_command(&copy.folder, command, &env, &run, &mut log, deadline)
            .map_err(|failure| failure.reason())?;
    }
    Ok(())
}

fn prepare(copy: &IsolatedCopy, settings: &CopySettings, run: &Run) -> Result<(), Failure> {
    let mut log = Log::open(copy)?;
    log.header(tr!("Préparation de la copie"));
    copy_files(copy, settings, &mut log)?;
    let env = command_environment(copy);
    let deadline = Instant::now() + SETUP_TIMEOUT;
    for command in &settings.setup {
        if run.is_cancelled() {
            return Err(Failure::Stopped);
        }
        run.step(command);
        run_command(&copy.folder, command, &env, run, &mut log, deadline)?;
    }
    log.line(tr!("Copie prête."));
    Ok(())
}

// Files

/// Copies into the copy the project's files that its settings name and git ignores. One the
/// copy has already is left as it is; one git follows, or does not ignore, stays out.
fn copy_files(copy: &IsolatedCopy, settings: &CopySettings, log: &mut Log) -> Result<(), Failure> {
    let mut bases = vec![PathBuf::new()];
    if settings.default_files && !copy.start_in.as_os_str().is_empty() {
        bases.push(copy.start_in.clone());
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    for base in &bases {
        for pattern in &settings.files {
            candidates.extend(
                config::matching(&copy.repository.join(base), pattern)
                    .into_iter()
                    .map(|path| base.join(path)),
            );
        }
    }
    candidates.sort();
    candidates.dedup();
    let candidates: Vec<PathBuf> = candidates
        .into_iter()
        .filter(|path| copy.folder.join(path).symlink_metadata().is_err())
        .collect();
    if candidates.is_empty() {
        return Ok(());
    }
    let ignored = super::ignored(&copy.repository, &candidates)
        .map_err(|e| Failure::Failed(e.to_string()))?;
    for path in candidates {
        if !ignored.contains(&path) {
            log.line(&tr!(
                "{0} n'est pas ignoré par git : il reste hors de la copie.",
                path.display()
            ));
            continue;
        }
        copy_path(&copy.repository.join(&path), &copy.folder.join(&path)).map_err(|e| {
            Failure::Failed(tr!("{0} n'a pas pu être recopié : {1}", path.display(), e))
        })?;
        log.line(&tr!("Recopié : {0}", path.display()));
    }
    Ok(())
}

/// A file, its content (through a link), or a folder and what it holds (its links to folders
/// left out: they could lead back into it).
fn copy_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let meta = std::fs::symlink_metadata(from)?;
    if meta.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() && entry.path().is_dir() {
                continue;
            }
            copy_path(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if meta.file_type().is_symlink() && from.is_dir() {
        return Ok(());
    }
    std::fs::copy(from, to).map(drop)
}

// Commands

/// Runs one command in `folder` through the shell, what it says going to the log, until its
/// end, `deadline`, or the run is cancelled.
fn run_command(
    folder: &Path,
    command: &str,
    env: &[(String, String)],
    run: &Run,
    log: &mut Log,
    deadline: Instant,
) -> Result<(), Failure> {
    log.line(&format!("$ {command}"));
    let not_started =
        |e: std::io::Error| Failure::Failed(tr!("« {0} » n'a pas pu démarrer : {1}", command, e));
    // One pipe: what it writes on its errors stays in its place among the rest.
    let (mut output, writes) = std::io::pipe().map_err(not_started)?;
    let mut shell = shell(command);
    shell
        .current_dir(folder)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(writes.try_clone().map_err(not_started)?)
        .stderr(writes);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own group: stopping it stops what it started.
        shell.process_group(0);
    }
    let mut child = shell.spawn().map_err(not_started)?;
    // It holds the pipe's end too: the reading would never finish.
    drop(shell);
    let (sender, finished) = std::sync::mpsc::channel::<()>();
    let lines = Arc::new(Mutex::new(Lines {
        log: log.file.try_clone().ok(),
        ..Lines::default()
    }));
    let writer = lines.clone();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok(read) = output.read(&mut buffer) {
            if read == 0 {
                break;
            }
            writer
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(&buffer[..read]);
        }
        writer.lock().unwrap_or_else(|e| e.into_inner()).finish();
        let _ = sender.send(());
    });
    let status = loop {
        let current = lines.lock().unwrap_or_else(|e| e.into_inner()).last();
        if !current.is_empty() {
            run.lock().last_line = current;
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if run.is_cancelled() || Instant::now() >= deadline {
            stop(&mut child);
            let _ = finished.recv_timeout(OUTPUT_WAIT);
            if run.is_cancelled() {
                log.line(tr!("Arrêté."));
                return Err(Failure::Stopped);
            }
            let failure = tr!("« {0} » n'a pas fini à temps : il a été arrêté.", command);
            log.line(&failure);
            return Err(Failure::Failed(failure));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // A program it left running in the background may still hold its output.
    let _ = finished.recv_timeout(OUTPUT_WAIT);
    let failure = match status {
        Some(status) if status.success() => return Ok(()),
        Some(status) => match status.code() {
            Some(code) => tr!("« {0} » a échoué (code {1}).", command, code),
            None => tr!("« {0} » s'est arrêté.", command),
        },
        None => tr!("« {0} » s'est arrêté.", command),
    };
    log.line(&failure);
    Err(Failure::Failed(failure))
}

/// `sh -c`, or `cmd /C` on Windows.
#[cfg(not(windows))]
fn shell(command: &str) -> Command {
    let mut shell = crate::util::command("/bin/sh");
    shell.args(["-c", command]);
    shell
}

/// `cmd` takes the rest of its line as it is, between the quotes `/S` removes: escaped as for any
/// other program, the command's own quotes would reach it as `\"`. Its messages in UTF-8, and one
/// line: it would stop at the first.
#[cfg(windows)]
fn shell(command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let command = command.lines().collect::<Vec<_>>().join(" & ");
    let mut shell = crate::util::command("cmd");
    shell.raw_arg(format!("/D /S /C \"chcp 65001>nul & {command}\""));
    shell
}

/// The polite request to stop, then the hard way, to the command and what it started.
pub(super) fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        let group = -(child.id() as i32);
        // SAFETY: a signal to the process group the command leads.
        unsafe { libc::kill(group, libc::SIGTERM) };
        let deadline = Instant::now() + STOP_GRACE;
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                // SAFETY: as above, for what it left running.
                unsafe { libc::kill(group, libc::SIGKILL) };
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        // SAFETY: as above.
        unsafe { libc::kill(group, libc::SIGKILL) };
    }
    // Nothing asks a program without a window to stop there: it goes with what it started.
    #[cfg(windows)]
    let _ = crate::util::command("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// A command's output, cut into the lines a terminal would end up showing: a line rewritten
/// with `\r` (a progress bar) is kept as it was last, colors and other escapes taken out.
/// Each line goes to the log as soon as it is finished.
#[derive(Default)]
struct Lines {
    current: Vec<u8>,
    /// The last line finished that said something.
    last_finished: String,
    log: Option<std::fs::File>,
}

impl Lines {
    /// Returns the lines `bytes` finish.
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut done = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                done.push(shown(&self.current));
                self.current.clear();
            } else {
                self.current.push(byte);
            }
        }
        self.write(&done);
        done
    }

    /// The output is over: the line being written is finished too.
    fn finish(&mut self) -> Vec<String> {
        if self.current.is_empty() {
            return Vec::new();
        }
        let last = vec![shown(&self.current)];
        self.current.clear();
        self.write(&last);
        last
    }

    fn write(&mut self, lines: &[String]) {
        if let Some(said) = lines.iter().rev().find(|line| !line.trim().is_empty()) {
            self.last_finished = said.clone();
        }
        if let Some(log) = &mut self.log {
            for line in lines {
                let _ = writeln!(log, "{line}");
            }
        }
    }

    /// What the command says last: the line being written, else the last one finished.
    fn last(&self) -> String {
        let current = shown(&self.current);
        if current.trim().is_empty() {
            self.last_finished.clone()
        } else {
            current
        }
    }
}

/// What a terminal shows of one line: after its last `\r`, without escapes, on one line.
fn shown(line: &[u8]) -> String {
    let text = String::from_utf8_lossy(line);
    let text = text
        .trim_end_matches('\r')
        .rsplit('\r')
        .next()
        .unwrap_or_default();
    let plain = without_escapes(text);
    crate::util::truncate(plain.trim_end(), MAX_LINE_CHARS)
}

/// `text` without its terminal escapes (colors, cursor moves, titles).
pub(super) fn without_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if !c.is_control() || c == '\t' {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            // CSI: parameters, then one final character.
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            // OSC: up to BEL or ESC \.
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The copy's log, appended to.
struct Log {
    file: std::fs::File,
}

impl Log {
    fn open(copy: &IsolatedCopy) -> Result<Self, Failure> {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path(copy))
            .map(|file| Self { file })
            .map_err(|e| {
                Failure::Failed(tr!(
                    "Le journal de la copie ne peut pas être écrit : {0}",
                    e
                ))
            })
    }

    fn header(&mut self, title: &str) {
        let at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(self.file, "\n— {title}, {at} —");
    }

    fn line(&mut self, text: &str) {
        let _ = writeln!(self.file, "{text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_progress_bar_shows_as_its_last_state() {
        let mut lines = Lines::default();
        assert!(lines.push(b"Progress 10%\rProgress 50%").is_empty());
        assert_eq!(lines.last(), "Progress 50%");
        assert_eq!(
            lines.push(b"\rProgress 100%\r\n\x1b[32madded 12 packages\x1b[0m\n"),
            ["Progress 100%", "added 12 packages"]
        );
        assert_eq!(lines.last(), "added 12 packages");
        lines.push(b"\x1b]0;title\x07done");
        assert_eq!(lines.finish(), ["done"]);
    }
}
