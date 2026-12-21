//! « Terminal » : the shells the user opens beside a session, in its project or its copy, to run
//! a server or the tests by hand. They are the user's own: Mirador types nothing in them, and
//! the agent does not see them.
//!
//! - Each is the login shell in a pseudo-terminal, with the user's login environment and, in a
//!   copy, the copy's own (`PORT`…).
//! - On macOS and Linux a keeper holds it ([`crate::hosted::keeper`]), as it holds the sessions:
//!   a server goes on when Mirador quits or updates, and « Quitter et arrêter les sessions »
//!   stops it. Elsewhere, or without a keeper, it ends with Mirador.
//! - What it writes is kept in a [`History`]; the interface is told that there is more and asks
//!   for what follows the last byte it drew. The drawing itself (colors, cursor, keyboard) is the
//!   interface's.
//! - A shell that ends (`exit`) leaves the list, except one that ends at once: its error stays to
//!   be read.

#[cfg(unix)]
pub mod frame;
pub mod history;
pub mod service;

pub use history::{History, Output};

use crate::hosted::Keeping;
#[cfg(unix)]
use crate::hosted::keeper;
use crate::hosted::{Spawn, command, login_env};
use crate::server::ChangeListener;
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// « Fermer » : the hang-up first, as when a terminal's window closes, the hard way past this.
pub const CLOSE_GRACE: Duration = Duration::from_secs(3);
/// A shell that ends sooner could not start properly: its last words stay on screen.
const SHORT_LIFE_MS: i64 = 2_000;

/// Rows and columns of the view that shows a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
}

impl Default for Size {
    fn default() -> Self {
        Self { rows: 24, cols: 80 }
    }
}

impl Size {
    /// A view being laid out has no size for a moment: programs do not take zero well.
    fn sane(self) -> Self {
        Self {
            rows: self.rows.clamp(2, 1000),
            cols: self.cols.clamp(10, 1000),
        }
    }

    pub(crate) fn pty(self) -> PtySize {
        let size = self.sane();
        PtySize {
            rows: size.rows,
            cols: size.cols,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TerminalError {
    #[error("{}", tr!("Le dossier {0} n’existe pas.", .0.display()))]
    NoFolder(PathBuf),
    #[error("{}", tr!("Le terminal n’a pas pu s’ouvrir : {0}", .0))]
    Open(String),
    #[error("{}", tr!("Ce terminal est fermé."))]
    Closed,
    #[error("{}", tr!("Écriture dans le terminal impossible : {0}", .0))]
    Write(String),
    #[error("{}", tr!("Le terminal ne s’est pas fermé."))]
    StillOpen,
}

/// A terminal as the interfaces list it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalStatus {
    pub id: String,
    /// Where it was opened.
    pub folder: PathBuf,
    /// Milliseconds.
    pub started_at: i64,
    pub is_running: bool,
}

/// Told the id of a terminal that wrote something, once until its output is read.
pub type OutputListener = Arc<dyn Fn(&str) + Send + Sync>;

/// The terminals open, the oldest first.
pub struct Terminals {
    list: Arc<Mutex<Vec<Arc<Terminal>>>>,
    on_change: Option<ChangeListener>,
    on_output: Arc<Mutex<Option<OutputListener>>>,
    /// `None`: they are Mirador's own, and end with it.
    keeping: Mutex<Option<Keeping>>,
    revision: Arc<AtomicU64>,
}

struct Terminal {
    id: String,
    folder: PathBuf,
    started_at: i64,
    /// The shell's, the leader of its session.
    pid: Option<u32>,
    line: Mutex<Line>,
    /// The connection to its keeper, cut when letting go (a paste may be holding `line`).
    #[cfg(unix)]
    connection: Mutex<Option<std::os::unix::net::UnixStream>>,
    size: Mutex<Size>,
    history: Mutex<History>,
    /// The interface was told of output it has not read yet.
    announced: AtomicBool,
    /// Mirador let go of its keeper: the end of the line is not the shell's.
    detached: AtomicBool,
    kept: bool,
    ended: Mutex<bool>,
    end: Condvar,
}

/// Where the keys go.
enum Line {
    Own {
        writer: Box<dyn Write + Send>,
        master: Box<dyn MasterPty + Send>,
    },
    #[cfg(unix)]
    Kept(std::os::unix::net::UnixStream),
    Closed,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Terminals {
    /// `on_change` is told when a terminal opens or ends.
    pub fn new(on_change: Option<ChangeListener>) -> Self {
        Self {
            list: Arc::default(),
            on_change,
            on_output: Arc::default(),
            keeping: Mutex::new(None),
            revision: Arc::default(),
        }
    }

    pub fn set_output_listener(&self, listener: OutputListener) {
        *lock(&self.on_output) = Some(listener);
    }

    /// From now on a keeper holds each terminal, and those left open when Mirador quit come back
    /// with what they wrote (macOS and Linux; nothing changes elsewhere).
    pub fn keep_with(&self, keeping: Keeping) {
        if !cfg!(unix) {
            return;
        }
        #[cfg(unix)]
        for manifest in keeper::list(&keeping.dir) {
            if manifest.protocol != keeper::PROTOCOL || self.find(&manifest.session_id).is_some() {
                continue;
            }
            let id = manifest.session_id.clone();
            let running = manifest.ended.is_none();
            let followed = running
                && keeper::connect(&keeping.dir, &id)
                    .is_ok_and(|stream| self.follow(&keeping.dir, manifest, stream).is_ok());
            if !followed {
                // Ended while Mirador was closed, or with a restart of the computer.
                keeper::remove(&keeping.dir, &id);
            }
        }
        *lock(&self.keeping) = Some(keeping);
        self.notify();
    }

    /// Opens the user's shell in `folder`; returns its id. Reads the login environment the first
    /// time (up to a few seconds): call it off the interface's thread.
    pub fn open(&self, folder: &Path, size: Size) -> Result<String, TerminalError> {
        if !folder.is_dir() {
            return Err(TerminalError::NoFolder(folder.to_path_buf()));
        }
        self.start(shell_spawn(folder, size))
    }

    /// Starts `spawn` in a terminal (the tests start something else than a shell).
    pub fn start(&self, spawn: Spawn) -> Result<String, TerminalError> {
        let id = spawn.session_id.clone();
        #[cfg(unix)]
        if let Some(keeping) = lock(&self.keeping).clone() {
            match keeper::launch(&keeping.program, &keeping.dir, &spawn) {
                Ok(_) => {
                    let failed = |e: std::io::Error| TerminalError::Open(e.to_string());
                    let manifest = keeper::read_manifest(&keeping.dir, &id)
                        .ok_or_else(|| failed(std::io::ErrorKind::NotFound.into()))?;
                    let stream = keeper::connect(&keeping.dir, &id).map_err(failed)?;
                    self.follow(&keeping.dir, manifest, stream)?;
                    self.notify();
                    return Ok(id);
                }
                Err(keeper::LaunchError::Refused(error)) => return Err(TerminalError::Open(error)),
                Err(keeper::LaunchError::Unusable(error)) => {
                    eprintln!("mirador: no keeper ({error}): the terminal runs in Mirador");
                }
            }
        }
        self.start_here(spawn)?;
        self.notify();
        Ok(id)
    }

    /// In Mirador's own process: the terminal ends with it.
    fn start_here(&self, spawn: Spawn) -> Result<(), TerminalError> {
        let failed = |e: &dyn std::fmt::Display| TerminalError::Open(e.to_string());
        let size = spawn.terminal.unwrap_or_default();
        let pair = native_pty_system()
            .openpty(size.pty())
            .map_err(|e| failed(&e))?;
        let mut command = CommandBuilder::new(&spawn.program);
        command.args(&spawn.args);
        command.cwd(&spawn.cwd);
        command.env_clear();
        for (key, value) in &spawn.env {
            command.env(key, value);
        }
        let mut child = pair.slave.spawn_command(command).map_err(|e| failed(&e))?;
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().map_err(|e| failed(&e))?;
        let writer = pair.master.take_writer().map_err(|e| failed(&e))?;
        let terminal = Arc::new(Terminal::new(
            spawn.session_id,
            spawn.cwd,
            crate::util::now_ms(),
            child.process_id(),
            Line::Own {
                writer,
                master: pair.master,
            },
            false,
        ));
        self.watch(terminal, reader, move |_| {
            let _ = child.wait();
            None
        })
    }

    /// A terminal its keeper holds: what it wrote so far, then what it writes.
    #[cfg(unix)]
    fn follow(
        &self,
        dir: &Path,
        manifest: keeper::Manifest,
        stream: std::os::unix::net::UnixStream,
    ) -> Result<(), TerminalError> {
        let dir = dir.to_path_buf();
        let terminal = Arc::new(Terminal::new(
            manifest.session_id,
            manifest.cwd,
            manifest.started_at,
            Some(manifest.pid).filter(|pid| *pid != 0),
            Line::Closed,
            true,
        ));
        terminal
            .hold(&stream)
            .map_err(|e| TerminalError::Open(e.to_string()))?;
        self.watch(terminal, Box::new(stream), move |terminal| {
            // The keeper writes that the shell ended before it lets go. When it did not, it only
            // dropped a Mirador that was not reading (asleep): the shell is still there.
            let runs = keeper::read_manifest(&dir, &terminal.id).is_some_and(|m| m.ended.is_none());
            if let Some(stream) = runs
                .then(|| keeper::connect(&dir, &terminal.id).ok())
                .flatten()
                .filter(|stream| terminal.hold(stream).is_ok())
            {
                lock(&terminal.history).restart();
                return Some(Box::new(stream));
            }
            keeper::remove(&dir, &terminal.id);
            None
        })
    }

    /// Lists `terminal` and follows it in a thread: every byte is read, so its program never
    /// waits. `at_end` gives what to read next when the terminal goes on, or tidies up.
    fn watch(
        &self,
        terminal: Arc<Terminal>,
        mut reader: Box<dyn Read + Send>,
        mut at_end: impl FnMut(&Terminal) -> Option<Box<dyn Read + Send>> + Send + 'static,
    ) -> Result<(), TerminalError> {
        lock(&self.list).push(Arc::clone(&terminal));
        let list = Arc::clone(&self.list);
        let on_change = self.on_change.clone();
        let on_output = Arc::clone(&self.on_output);
        let revision = Arc::clone(&self.revision);
        let id = terminal.id.clone();
        let followed = std::thread::Builder::new()
            .name("mirador-terminal".into())
            .spawn(move || {
                let mut buffer = [0u8; 16 * 1024];
                loop {
                    match reader.read(&mut buffer) {
                        Ok(n) if n > 0 => {
                            lock(&terminal.history).push(&buffer[..n]);
                            if !terminal.announced.swap(true, Ordering::SeqCst) {
                                let listener = lock(&on_output).clone();
                                if let Some(listener) = listener {
                                    listener(&terminal.id);
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        // Nothing more, or EIO once the shell's side is closed.
                        _ => {
                            if terminal.detached.load(Ordering::SeqCst) {
                                return;
                            }
                            match at_end(&terminal) {
                                Some(next) => reader = next,
                                None => break,
                            }
                        }
                    }
                }
                *lock(&terminal.line) = Line::Closed;
                *lock(&terminal.ended) = true;
                terminal.end.notify_all();
                if crate::util::now_ms() - terminal.started_at >= SHORT_LIFE_MS {
                    lock(&list).retain(|t| t.id != terminal.id);
                }
                revision.fetch_add(1, Ordering::SeqCst);
                if let Some(notify) = on_change {
                    notify();
                }
            });
        followed.map(|_| ()).map_err(|e| {
            lock(&self.list).retain(|t| t.id != id);
            TerminalError::Open(e.to_string())
        })
    }

    /// One more each time a terminal opens or ends.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    pub fn list(&self) -> Vec<TerminalStatus> {
        lock(&self.list).iter().map(|t| t.status()).collect()
    }

    /// What `id` wrote after `from` (everything kept when `None`). The next output is announced
    /// again.
    pub fn read(&self, id: &str, from: Option<u64>) -> Result<Output, TerminalError> {
        let terminal = self.find(id).ok_or(TerminalError::Closed)?;
        // Before reading: what comes in between is announced once more, never forgotten.
        terminal.announced.store(false, Ordering::SeqCst);
        let output = lock(&terminal.history).read(from);
        Ok(output)
    }

    /// The keys typed, a paste. May wait for a program that reads slowly: call it off the
    /// interface's thread.
    pub fn write(&self, id: &str, bytes: &[u8]) -> Result<(), TerminalError> {
        let terminal = self.find(id).ok_or(TerminalError::Closed)?;
        let written = match &mut *lock(&terminal.line) {
            Line::Own { writer, .. } => writer.write_all(bytes).and_then(|()| writer.flush()),
            #[cfg(unix)]
            Line::Kept(stream) => stream.write_all(&frame::Frame::Input(bytes.to_vec()).encode()),
            Line::Closed => return Err(TerminalError::Closed),
        };
        written.map_err(|e| TerminalError::Write(e.to_string()))
    }

    /// The view that shows `id` has another size.
    pub fn resize(&self, id: &str, size: Size) -> Result<(), TerminalError> {
        let terminal = self.find(id).ok_or(TerminalError::Closed)?;
        let size = size.sane();
        if std::mem::replace(&mut *lock(&terminal.size), size) == size {
            return Ok(());
        }
        let resized = match &mut *lock(&terminal.line) {
            Line::Own { master, .. } => master.resize(size.pty()).map_err(|e| e.to_string()),
            #[cfg(unix)]
            Line::Kept(stream) => stream
                .write_all(&frame::Frame::Resize(size).encode())
                .map_err(|e| e.to_string()),
            Line::Closed => return Err(TerminalError::Closed),
        };
        resized.map_err(TerminalError::Write)
    }

    /// What runs in the terminal now (« pnpm dev »); `None` at the prompt.
    pub fn foreground(&self, id: &str) -> Option<String> {
        let terminal = self.find(id).filter(|t| !*lock(&t.ended))?;
        foreground::of(terminal.pid?).map(|(_, command)| command)
    }

    /// Closes the terminal, and stops what runs in it. Returns once it is over: call it off the
    /// interface's thread.
    pub fn close(&self, id: &str, grace: Duration) -> Result<(), TerminalError> {
        let Some(terminal) = self.find(id) else {
            return Ok(());
        };
        let closed = close_all(std::slice::from_ref(&terminal), grace);
        if closed {
            lock(&self.list).retain(|t| t.id != id);
            self.notify();
            Ok(())
        } else {
            Err(TerminalError::StillOpen)
        }
    }

    /// Closes the terminals opened in `folder` or under it (a copy about to be removed).
    pub fn close_in(&self, folder: &Path, grace: Duration) -> Result<(), TerminalError> {
        let there: Vec<Arc<Terminal>> = lock(&self.list)
            .iter()
            .filter(|t| t.folder.starts_with(folder))
            .cloned()
            .collect();
        if there.is_empty() {
            return Ok(());
        }
        let closed = close_all(&there, grace);
        lock(&self.list).retain(|t| !(t.folder.starts_with(folder) && *lock(&t.ended)));
        self.notify();
        if closed {
            Ok(())
        } else {
            Err(TerminalError::StillOpen)
        }
    }

    /// Mirador quits: the kept terminals go on, its own close.
    pub fn on_quit(&self, grace: Duration) {
        let terminals = lock(&self.list).clone();
        let (kept, own): (Vec<_>, Vec<_>) = terminals.into_iter().partition(|t| t.kept);
        for terminal in kept {
            terminal.detach();
        }
        close_all(&own, grace);
    }

    /// « Quitter et arrêter les sessions » : the terminals too.
    pub fn close_everything(&self, grace: Duration) {
        close_all(&lock(&self.list).clone(), grace);
    }

    fn find(&self, id: &str) -> Option<Arc<Terminal>> {
        lock(&self.list).iter().find(|t| t.id == id).cloned()
    }

    fn notify(&self) {
        self.revision.fetch_add(1, Ordering::SeqCst);
        if let Some(notify) = &self.on_change {
            notify();
        }
    }
}

impl Drop for Terminals {
    fn drop(&mut self) {
        for terminal in lock(&self.list).iter() {
            if terminal.kept {
                terminal.detach();
            } else {
                terminal.signal(false);
            }
        }
    }
}

/// Every terminal gets the hang-up at once, then each is waited for, and what ran in it: a
/// server that ignores the hang-up would keep its port without its terminal. True once all ended.
fn close_all(terminals: &[Arc<Terminal>], grace: Duration) -> bool {
    let running: Vec<Option<u32>> = terminals.iter().map(|t| t.signal(false)).collect();
    let deadline = Instant::now() + grace;
    let mut all = true;
    for (terminal, command) in terminals.iter().zip(running) {
        if !terminal.wait(deadline.saturating_duration_since(Instant::now())) {
            terminal.signal(true);
            all &= terminal.wait(Duration::from_secs(2));
        }
        if let Some(group) = command {
            foreground::end(group, deadline);
        }
    }
    all
}

impl Terminal {
    fn new(
        id: String,
        folder: PathBuf,
        started_at: i64,
        pid: Option<u32>,
        line: Line,
        kept: bool,
    ) -> Self {
        Self {
            id,
            folder,
            started_at,
            pid,
            line: Mutex::new(line),
            #[cfg(unix)]
            connection: Mutex::new(None),
            // Not the size of the view yet: its first one is always told.
            size: Mutex::new(Size { rows: 0, cols: 0 }),
            history: Mutex::default(),
            announced: AtomicBool::new(false),
            detached: AtomicBool::new(false),
            kept,
            ended: Mutex::new(false),
            end: Condvar::new(),
        }
    }

    fn status(&self) -> TerminalStatus {
        TerminalStatus {
            id: self.id.clone(),
            folder: self.folder.clone(),
            started_at: self.started_at,
            is_running: !*lock(&self.ended),
        }
    }

    /// The keys go through `stream` from now on.
    #[cfg(unix)]
    fn hold(&self, stream: &std::os::unix::net::UnixStream) -> std::io::Result<()> {
        let (writing, held) = (stream.try_clone()?, stream.try_clone()?);
        // The old one first: a key waiting on it lets `line` go.
        *lock(&self.connection) = Some(held);
        *lock(&self.line) = Line::Kept(writing);
        Ok(())
    }

    /// Lets go of its keeper, which goes on without Mirador.
    fn detach(&self) {
        self.detached.store(true, Ordering::SeqCst);
        #[cfg(unix)]
        if let Some(connection) = &*lock(&self.connection) {
            let _ = connection.shutdown(std::net::Shutdown::Both);
        }
    }

    /// To what runs in the terminal and to its shell, each in a process group of its own: the
    /// hang-up a closed terminal sends, or the hard stop. Returns the group of what runs in it.
    fn signal(&self, hard: bool) -> Option<u32> {
        if *lock(&self.ended) {
            return None;
        }
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            let signal = if hard { libc::SIGKILL } else { libc::SIGHUP };
            let running = foreground::of(pid).map(|(group, _)| group);
            if let Some(group) = running {
                crate::hosted::signal_group(group, signal);
            }
            crate::hosted::signal_group(pid, signal);
            return running;
        }
        // Windows: closing the console ends what is attached to it.
        let _ = hard;
        *lock(&self.line) = Line::Closed;
        None
    }

    /// Waits up to `timeout` for the end; true once it ended.
    fn wait(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut ended = lock(&self.ended);
        while !*ended {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            ended = match self.end.wait_timeout(ended, left) {
                Ok((guard, _)) => guard,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
        true
    }
}

/// The user's login shell, as their terminal starts it.
fn shell_spawn(folder: &Path, size: Size) -> Spawn {
    let base = login_env::login_environment();
    let shell = base
        .iter()
        .find(|(key, _)| key == "SHELL")
        .map(|(_, value)| value.clone())
        .filter(|shell| !shell.is_empty())
        .unwrap_or_else(default_shell);
    let mut env = command::env_in(folder, base);
    env.retain(|(key, _)| key != "TERM_PROGRAM" && key != "TERM_PROGRAM_VERSION");
    env.push(("TERM_PROGRAM".into(), "Mirador".into()));
    Spawn {
        session_id: command::new_session_id(),
        program: shell.into(),
        args: if cfg!(unix) {
            vec!["-l".into()]
        } else {
            Vec::new()
        },
        cwd: folder.to_path_buf(),
        env,
        terminal: Some(size.sane()),
    }
}

fn default_shell() -> String {
    if cfg!(windows) {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    } else if cfg!(target_os = "macos") {
        "/bin/zsh".into()
    } else {
        "/bin/sh".into()
    }
}

mod foreground {
    use std::process::Command;
    use std::time::Instant;

    /// Waits until `deadline` for a group that got the hang-up, then stops it the hard way.
    pub fn end(group: u32, deadline: Instant) {
        #[cfg(unix)]
        if let Ok(id) = libc::pid_t::try_from(group) {
            // SAFETY: signal 0 only checks that the group exists.
            while unsafe { libc::kill(-id, 0) } == 0 {
                if Instant::now() >= deadline {
                    // SAFETY: only sends a signal, to the group just seen.
                    unsafe { libc::kill(-id, libc::SIGKILL) };
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        #[cfg(not(unix))]
        let _ = (group, deadline);
    }

    /// The group of processes in front in the terminal of the shell `pid`, and its command;
    /// `None` when that is the shell itself.
    pub fn of(pid: u32) -> Option<(u32, String)> {
        if !cfg!(unix) {
            return None;
        }
        let group: u32 = ps(&["-o", "tpgid=", "-p", &pid.to_string()])?
            .parse()
            .ok()?;
        if group == pid || group <= 1 {
            return None;
        }
        let command = ps(&["-o", "command=", "-p", &group.to_string()])?;
        Some((group, short(&command)))
    }

    fn ps(args: &[&str]) -> Option<String> {
        let output = Command::new("/bin/ps").args(args).output().ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (output.status.success() && !text.is_empty()).then_some(text)
    }

    /// « node /opt/homebrew/bin/pnpm dev » → « node pnpm dev », on one short line.
    pub(super) fn short(command: &str) -> String {
        const MAX_CHARS: usize = 60;
        let words: Vec<&str> = command
            .split_whitespace()
            .map(|word| match word.rsplit_once('/') {
                Some((_, name)) if !name.is_empty() && !word.contains("://") => name,
                _ => word,
            })
            .collect();
        let text = words.join(" ");
        if text.chars().count() <= MAX_CHARS {
            return text;
        }
        let cut: String = text.chars().take(MAX_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::sync::atomic::AtomicUsize;

    #[cfg(unix)]
    fn script(folder: &Path, body: &str) -> Spawn {
        Spawn {
            session_id: command::new_session_id(),
            program: "/bin/sh".into(),
            args: vec!["-c".into(), body.into()],
            cwd: folder.into(),
            env: vec![("PATH".into(), "/usr/bin:/bin".into())],
            terminal: Some(Size { rows: 30, cols: 90 }),
        }
    }

    #[cfg(unix)]
    fn until(what: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[cfg(unix)]
    fn text(terminals: &Terminals, id: &str) -> String {
        String::from_utf8_lossy(&terminals.read(id, None).unwrap().bytes).into_owned()
    }

    #[test]
    #[cfg(unix)]
    fn a_terminal_answers_and_follows_its_view() {
        let folder = tempfile::tempdir().unwrap();
        let terminals = Terminals::new(None);
        let told = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&told);
        terminals.set_output_listener(Arc::new(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        let id = terminals
            .start(script(
                folder.path(),
                "stty size; read line; echo \"got $line\"; stty size; read end",
            ))
            .unwrap();
        assert!(until(|| text(&terminals, &id).contains("30 90")));
        terminals
            .resize(
                &id,
                Size {
                    rows: 40,
                    cols: 120,
                },
            )
            .unwrap();
        terminals.write(&id, b"hello\r").unwrap();
        assert!(until(|| {
            let shown = text(&terminals, &id);
            shown.contains("got hello") && shown.contains("40 120")
        }));
        assert!(told.load(Ordering::SeqCst) > 0);

        let listed = terminals.list();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].is_running);
        terminals.close(&id, CLOSE_GRACE).unwrap();
        assert!(terminals.list().is_empty());
        assert!(matches!(
            terminals.write(&id, b"a"),
            Err(TerminalError::Closed)
        ));
    }

    #[test]
    #[cfg(unix)]
    fn closing_a_copy_closes_its_terminals_only() {
        let root = tempfile::tempdir().unwrap();
        let (copy, project) = (root.path().join("copy"), root.path().join("project"));
        let inside = copy.join("web");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        let terminals = Terminals::new(None);
        terminals.start(script(&inside, "sleep 60")).unwrap();
        let other = terminals.start(script(&project, "sleep 60")).unwrap();
        terminals.close_in(&copy, CLOSE_GRACE).unwrap();
        let left: Vec<String> = terminals.list().into_iter().map(|t| t.id).collect();
        assert_eq!(left, [other]);
    }

    #[test]
    #[cfg(unix)]
    fn a_shell_that_cannot_start_leaves_its_words() {
        let folder = tempfile::tempdir().unwrap();
        let terminals = Terminals::new(None);
        let id = terminals
            .start(script(folder.path(), "echo broken; exit 3"))
            .unwrap();
        assert!(until(|| terminals.list().iter().any(|t| !t.is_running)));
        assert!(text(&terminals, &id).contains("broken"));
        terminals.close(&id, CLOSE_GRACE).unwrap();
        assert!(terminals.list().is_empty());
    }

    #[test]
    fn the_running_command_is_named_shortly() {
        assert_eq!(
            foreground::short("node /opt/homebrew/bin/pnpm dev --port 41000"),
            "node pnpm dev --port 41000"
        );
        assert_eq!(
            foreground::short("curl https://example.com/a"),
            "curl https://example.com/a"
        );
        assert_eq!(foreground::short(&"a".repeat(80)).chars().count(), 60);
    }

    #[test]
    fn a_folder_that_is_gone_is_refused() {
        let terminals = Terminals::new(None);
        assert!(matches!(
            terminals.open(Path::new("/nowhere/at/all"), Size::default()),
            Err(TerminalError::NoFolder(_))
        ));
    }
}
