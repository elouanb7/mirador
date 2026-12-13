//! « Sessions sans éditeur (essai) » : Mirador starts the user's own `claude`, interactive (not
//! `claude -p`, not the Agent SDK), in a pseudo-terminal it owns, in the workspace's folder (or
//! the scratch folder of « Sans workspace »). The chat is that session's window: no editor
//! window (about 0.9 GB each) for it.
//!
//! - Every message is typed by the user in Mirador's composer and written into the terminal
//!   ([`input`]); Mirador writes nothing on its own, answers no dialog on its own.
//! - Replies show from the transcript, permissions and questions come through the hooks, as
//!   for the editor's sessions: the session id given to `claude --session-id` ([`command`])
//!   links the process to both.
//! - The terminal's output is drained all the time (a full pty would block Claude Code) and
//!   drawn by [`screen`], which spots the blocking screens the hooks do not cover (folder
//!   trust, first run…). They wait in the same queue as the requests ([`waiting`]: the notch,
//!   the window, the chat), with their buttons; the key goes only on a click.
//! - The sessions stop when Mirador quits ([`HostedSessions::stop_all`]; and if Mirador dies,
//!   the terminal closes with it and Claude Code gets the hang-up a closed terminal sends).
//!
//! The pty is `portable-pty` (WezTerm's): ConPTY on Windows, so the Windows and Linux app can
//! host sessions through the same calls.

pub mod command;
pub mod history;
pub mod input;
pub mod login_env;
pub mod screen;
pub mod takeover;
pub mod waiting;

pub use command::Spawn;
pub use screen::{DialogAction, DialogKind, Key, ShownDialog};

use crate::server::ChangeListener;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// After the paste, before Enter: Claude Code takes a long paste in a moment, and an Enter
/// that arrives inside it would be taken as a line break.
const PASTE_SETTLE: Duration = Duration::from_millis(120);
/// « Arrêter » : the hang-up first (Claude Code saves and leaves, as when its terminal is
/// closed), the hard way past this.
pub const STOP_GRACE: Duration = Duration::from_secs(4);
/// Lines of the screen the chat may show (an unexpected stop, for instance).
pub const TAIL_LINES: usize = 12;
/// A blocking screen joins the queue once shown this long, as a request does
/// (`engine::REVEAL_DELAY_MS`): one that flashes by during a redraw, or a permission whose hook
/// is about to bring it, never shows.
pub const REVEAL_DELAY: Duration = Duration::from_millis(crate::engine::REVEAL_DELAY_MS as u64);

#[derive(Debug, thiserror::Error)]
pub enum HostedError {
    #[error(
        "{}",
        tr!("Claude Code introuvable sur ce Mac : la commande claude n’est ni dans le PATH du terminal, ni dans les dossiers d’installation habituels.")
    )]
    ClaudeCodeMissing,
    #[error("{}", tr!("Le dossier {0} n’existe pas.", .0.display()))]
    NoFolder(PathBuf),
    #[error("{}", tr!("Cette session ne tourne pas dans Mirador."))]
    NotHosted,
    #[error("{}", tr!("La session s’est arrêtée : plus rien ne peut lui être envoyé."))]
    Exited,
    #[error(
        "{}",
        tr!("Claude Code attend d’abord une réponse dans son terminal : « {0} ».", .0)
    )]
    DialogShown(&'static str),
    #[error("{}", tr!("Ce choix n’est plus affiché par Claude Code."))]
    DialogGone,
    #[error(
        "{}",
        tr!("Le terminal de la session n’accepte pas le collage : le message doit tenir sur une ligne, sans tabulation.")
    )]
    NeedsPaste,
    #[error("{}", tr!("Cette session tourne déjà dans Mirador."))]
    AlreadyRunning,
    #[error("{}", tr!("Claude Code n’a pas pu démarrer : {0}", .0))]
    Spawn(String),
    #[error("{}", tr!("Écriture dans le terminal impossible : {0}", .0))]
    Write(String),
    #[error("{}", tr!("La session ne s’est pas arrêtée."))]
    StillRunning,
}

/// How a hosted session ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    /// The exit code; `None` when a signal stopped it.
    pub code: Option<u32>,
    /// « Arrêter », « Reprendre dans Cursor » or Mirador quitting stopped it.
    pub by_mirador: bool,
    /// Mirador let it go because another process opened the same conversation
    /// (`takeover::taken_elsewhere`).
    pub taken_elsewhere: bool,
    /// Milliseconds.
    pub at: i64,
}

impl Exit {
    /// One line for the chat.
    pub fn label(&self) -> String {
        if self.taken_elsewhere {
            return tr!("Conversation ouverte ailleurs : Mirador l’a lâchée.").to_string();
        }
        match (self.by_mirador, self.code) {
            (true, _) => tr!("Session arrêtée depuis Mirador.").to_string(),
            (false, Some(0)) => tr!("Claude Code s’est arrêté.").to_string(),
            (false, Some(code)) => tr!("Claude Code s’est arrêté (code {0}).", code),
            (false, None) => tr!("Claude Code s’est arrêté (signal reçu).").to_string(),
        }
    }
}

/// A hosted session as the interfaces read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub session_id: String,
    pub cwd: PathBuf,
    /// Milliseconds.
    pub started_at: i64,
    /// `None` while it runs.
    pub exit: Option<Exit>,
    /// The blocking screen waiting for the user, if any (never while stopped, nor once a
    /// click answered it).
    pub dialog: Option<ShownDialog>,
    /// A permission prompt's own lines (the tool, the command); empty otherwise.
    pub prompt: Vec<String>,
    /// The screen's last lines that hold something.
    pub tail: Vec<String>,
}

impl Status {
    pub fn is_running(&self) -> bool {
        self.exit.is_none()
    }
}

/// Told the session id and how it ended when a hosted session's process ended (the server
/// closes it in the store when no hook did).
pub type ExitListener = Arc<dyn Fn(&str, &Exit) + Send + Sync>;

/// The sessions Mirador runs, by session id. Stopped ones stay until started again or
/// forgotten, so the chat can tell how they ended.
pub struct HostedSessions {
    sessions: Mutex<HashMap<String, Arc<Process>>>,
    on_change: Option<ChangeListener>,
    on_exit: Arc<Mutex<Option<ExitListener>>>,
}

/// One `claude` in its pty.
struct Process {
    session_id: String,
    cwd: PathBuf,
    started_at: i64,
    pid: Option<u32>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// Kept open while it runs (its size, and the terminal itself on Windows).
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    screen: Mutex<screen::Screen>,
    exit: Mutex<Option<Exit>>,
    exited: Condvar,
    /// Set before Mirador stops it: its end is then « arrêtée depuis Mirador ».
    stopping: Mutex<bool>,
    /// Set before Mirador lets it go for another process (`let_go`).
    released: Mutex<bool>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl HostedSessions {
    /// `on_change` is told whenever what the chat shows changes: a dialog appears or goes, a
    /// session starts or ends.
    pub fn new(on_change: Option<ChangeListener>) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            on_change,
            on_exit: Arc::new(Mutex::new(None)),
        }
    }

    /// Told the session id each time a process ends.
    pub fn set_exit_listener(&self, listener: ExitListener) {
        *lock(&self.on_exit) = Some(listener);
    }

    /// Starts `spawn` in a new pseudo-terminal and drains its output from now on.
    pub fn start(&self, spawn: Spawn) -> Result<(), HostedError> {
        if self.is_running(&spawn.session_id) {
            return Err(HostedError::AlreadyRunning);
        }
        let failed = |e: &dyn std::fmt::Display| HostedError::Spawn(e.to_string());
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: screen::ROWS,
                cols: screen::COLS,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| failed(&e))?;
        let mut command = CommandBuilder::new(&spawn.program);
        command.args(&spawn.args);
        command.cwd(&spawn.cwd);
        command.env_clear();
        for (key, value) in &spawn.env {
            command.env(key, value);
        }
        let mut child = pair.slave.spawn_command(command).map_err(|e| failed(&e))?;
        // Only the child holds the terminal's other end: its output ends when it does.
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().map_err(|e| failed(&e))?;
        let writer = pair.master.take_writer().map_err(|e| failed(&e))?;
        let process = Arc::new(Process {
            session_id: spawn.session_id.clone(),
            cwd: spawn.cwd.clone(),
            started_at: crate::util::now_ms(),
            pid: child.process_id(),
            writer: Mutex::new(writer),
            killer: Mutex::new(child.clone_killer()),
            master: Mutex::new(Some(pair.master)),
            screen: Mutex::new(screen::Screen::new()),
            exit: Mutex::new(None),
            exited: Condvar::new(),
            stopping: Mutex::new(false),
            released: Mutex::new(false),
        });
        lock(&self.sessions).insert(spawn.session_id.clone(), Arc::clone(&process));

        let on_change = self.on_change.clone();
        let drained = Arc::clone(&process);
        std::thread::Builder::new()
            .name("mirador-hosted-read".into())
            .spawn(move || drain(reader, &drained, on_change.as_ref()))
            .map_err(|e| failed(&e))?;

        let on_change = self.on_change.clone();
        let on_exit = Arc::clone(&self.on_exit);
        let watched = Arc::clone(&process);
        std::thread::Builder::new()
            .name("mirador-hosted-wait".into())
            .spawn(move || {
                let status = child.wait();
                let code = match &status {
                    Ok(status) if status.signal().is_none() => Some(status.exit_code()),
                    _ => None,
                };
                let exit = Exit {
                    code,
                    by_mirador: *lock(&watched.stopping),
                    taken_elsewhere: *lock(&watched.released),
                    at: crate::util::now_ms(),
                };
                *lock(&watched.exit) = Some(exit.clone());
                watched.exited.notify_all();
                // The terminal goes with it.
                lock(&watched.master).take();
                let listener = lock(&on_exit).clone();
                if let Some(listener) = listener {
                    listener(&watched.session_id, &exit);
                }
                if let Some(notify) = &on_change {
                    notify();
                }
            })
            .map_err(|e| failed(&e))?;
        self.notify();
        Ok(())
    }

    /// Whether `session_id` runs in Mirador now.
    pub fn is_running(&self, session_id: &str) -> bool {
        self.process(session_id)
            .is_some_and(|p| lock(&p.exit).is_none())
    }

    /// The sessions running now, with their process's id (what Claude Code's own list of
    /// processes names them by, `live_sessions`).
    pub fn running_pids(&self) -> Vec<(String, Option<u32>)> {
        lock(&self.sessions)
            .values()
            .filter(|p| lock(&p.exit).is_none())
            .map(|p| (p.session_id.clone(), p.pid))
            .collect()
    }

    /// The sessions running now.
    pub fn running(&self) -> Vec<String> {
        lock(&self.sessions)
            .values()
            .filter(|p| lock(&p.exit).is_none())
            .map(|p| p.session_id.clone())
            .collect()
    }

    /// Where a hosted session stands; `None` when Mirador did not start it in this run (or
    /// forgot it).
    pub fn status(&self, session_id: &str) -> Option<Status> {
        let process = self.process(session_id)?;
        let exit = lock(&process.exit).clone();
        let screen = lock(&process.screen);
        let dialog = if exit.is_none() {
            screen.dialog()
        } else {
            None
        };
        Some(Status {
            session_id: process.session_id.clone(),
            cwd: process.cwd.clone(),
            started_at: process.started_at,
            prompt: if dialog.is_some() {
                screen.prompt_lines()
            } else {
                Vec::new()
            },
            dialog,
            tail: screen.tail(TAIL_LINES),
            exit,
        })
    }

    /// The running sessions that wait on a blocking screen, with it (`waiting` lists them).
    pub fn dialogs(&self) -> Vec<waiting::Blocked> {
        let processes: Vec<Arc<Process>> = lock(&self.sessions).values().cloned().collect();
        processes
            .iter()
            .filter(|p| lock(&p.exit).is_none())
            .filter_map(|p| {
                let screen = lock(&p.screen);
                let dialog = screen.dialog()?;
                Some(waiting::Blocked {
                    session_id: p.session_id.clone(),
                    dialog,
                    prompt: screen.prompt_lines(),
                })
            })
            .collect()
    }

    /// The user's message, after their ↩: pasted, then Enter. Refused while a dialog waits (the
    /// Enter would answer it).
    pub fn send(&self, session_id: &str, text: &str) -> Result<(), HostedError> {
        let process = self.running_process(session_id)?;
        let bytes = {
            let screen = lock(&process.screen);
            // Answered or not: while it shows, an Enter would go into it.
            if let Some(dialog) = screen.shown() {
                return Err(HostedError::DialogShown(dialog.kind.title()));
            }
            input::message_bytes(text, screen.bracketed_paste())?
        };
        let mut writer = lock(&process.writer);
        write_all(&mut writer, &bytes)?;
        std::thread::sleep(PASTE_SETTLE);
        write_all(&mut writer, input::ENTER)
    }

    /// « Interrompre » : Échap, as in the terminal (Claude stops its turn; the session stays).
    pub fn interrupt(&self, session_id: &str) -> Result<(), HostedError> {
        let process = self.running_process(session_id)?;
        let mut writer = lock(&process.writer);
        write_all(&mut writer, input::ESCAPE)
    }

    /// A dialog's button, clicked by the user: its key, if the dialog `dialog_id` still waits.
    /// Once per dialog: a second click (the notch and the chat, a double click) finds it
    /// answered, and the next prompt of the same kind is never answered by a stale card.
    pub fn answer_dialog(
        &self,
        session_id: &str,
        dialog_id: u64,
        action: usize,
    ) -> Result<(), HostedError> {
        let process = self.running_process(session_id)?;
        let key = {
            let mut screen = lock(&process.screen);
            let dialog = screen
                .dialog()
                .filter(|d| d.id == dialog_id)
                .ok_or(HostedError::DialogGone)?;
            let key = dialog
                .kind
                .actions()
                .get(action)
                .ok_or(HostedError::DialogGone)?
                .key;
            screen.mark_answered();
            key
        };
        let written = {
            let mut writer = lock(&process.writer);
            write_all(&mut writer, key.bytes())
        };
        if written.is_err() {
            lock(&process.screen).unmark_answered(dialog_id);
        }
        // The card leaves at once, in every window.
        self.notify();
        written
    }

    /// The hooks answered a permission of this session (the user's click on its card): the
    /// same prompt in the terminal is about to go, and is no longer listed. What Claude Code
    /// draws next is a new screen.
    pub fn hook_answered(&self, session_id: &str) {
        if let Some(process) = self.process(session_id) {
            let mut screen = lock(&process.screen);
            if screen
                .dialog()
                .is_some_and(|d| d.kind == DialogKind::Permission)
            {
                screen.mark_answered();
            }
        }
    }

    /// « Arrêter » : the hang-up a closed terminal sends (Claude Code saves its session and
    /// leaves), then the hard way after `grace`. Returns once the process is gone. Blocks: call
    /// it off the interface's thread.
    pub fn stop(&self, session_id: &str, grace: Duration) -> Result<(), HostedError> {
        let process = self.process(session_id).ok_or(HostedError::NotHosted)?;
        if lock(&process.exit).is_some() {
            return Ok(());
        }
        *lock(&process.stopping) = true;
        process.hang_up();
        if process.wait(grace) {
            return Ok(());
        }
        process.kill();
        if process.wait(Duration::from_secs(2)) {
            Ok(())
        } else {
            Err(HostedError::StillRunning)
        }
    }

    /// Another process opened the conversation (`takeover::taken_elsewhere`): Mirador's own
    /// leaves as on « Arrêter », and its end says why.
    pub fn let_go(&self, session_id: &str, grace: Duration) -> Result<(), HostedError> {
        let process = self.process(session_id).ok_or(HostedError::NotHosted)?;
        if lock(&process.exit).is_none() {
            *lock(&process.released) = true;
        }
        self.stop(session_id, grace)
    }

    /// Mirador quits: every session gets the hang-up at once, then each is waited for.
    pub fn stop_all(&self, grace: Duration) {
        let processes: Vec<Arc<Process>> = lock(&self.sessions).values().cloned().collect();
        let running: Vec<&Arc<Process>> = processes
            .iter()
            .filter(|p| lock(&p.exit).is_none())
            .collect();
        for process in &running {
            *lock(&process.stopping) = true;
            process.hang_up();
        }
        let deadline = Instant::now() + grace;
        for process in &running {
            let left = deadline.saturating_duration_since(Instant::now());
            if !process.wait(left) {
                process.kill();
            }
        }
    }

    /// Drops a stopped session from the list (a running one stays).
    pub fn forget(&self, session_id: &str) {
        let mut sessions = lock(&self.sessions);
        if sessions
            .get(session_id)
            .is_some_and(|p| lock(&p.exit).is_some())
        {
            sessions.remove(session_id);
        }
    }

    fn process(&self, session_id: &str) -> Option<Arc<Process>> {
        lock(&self.sessions).get(session_id).cloned()
    }

    fn running_process(&self, session_id: &str) -> Result<Arc<Process>, HostedError> {
        let process = self.process(session_id).ok_or(HostedError::NotHosted)?;
        if lock(&process.exit).is_some() {
            return Err(HostedError::Exited);
        }
        Ok(process)
    }

    fn notify(&self) {
        if let Some(notify) = &self.on_change {
            notify();
        }
    }
}

impl Drop for HostedSessions {
    /// The registry goes away (tests, a server dropped): its sessions get the hang-up.
    fn drop(&mut self) {
        for process in lock(&self.sessions).values() {
            if lock(&process.exit).is_none() {
                *lock(&process.stopping) = true;
                process.hang_up();
            }
        }
    }
}

impl Process {
    /// The hang-up, to the whole process group (Claude Code and what it started in the
    /// terminal), as a closed terminal sends it.
    fn hang_up(&self) {
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            signal_group(pid, libc::SIGHUP);
            return;
        }
        let _ = lock(&self.killer).kill();
    }

    /// The hard way.
    fn kill(&self) {
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            signal_group(pid, libc::SIGKILL);
            return;
        }
        // Windows: TerminateProcess.
        let _ = lock(&self.killer).kill();
    }

    /// Waits up to `timeout` for the end; true once it ended.
    fn wait(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut exit = lock(&self.exit);
        while exit.is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            exit = match self.exited.wait_timeout(exit, left) {
                Ok((guard, _)) => guard,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
        true
    }
}

/// `kill(-pid, signal)`: portable-pty starts the child as the leader of a new session and
/// process group, so its group id is its pid. Falls back to the process alone.
#[cfg(unix)]
fn signal_group(pid: u32, signal: libc::c_int) {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return;
    };
    // SAFETY: kill(2) only sends a signal; a stale pid fails with ESRCH.
    unsafe {
        if libc::kill(-pid, signal) != 0 {
            libc::kill(pid, signal);
        }
    }
}

/// Reads the terminal until the program closes it: every byte is drawn, so the program never
/// blocks on a full pty, and a dialog that appears or goes is announced; a new one again once
/// its reveal delay is over, when it joins the queue.
fn drain(mut reader: Box<dyn Read + Send>, process: &Process, on_change: Option<&ChangeListener>) {
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                let (changed, appeared) = {
                    let mut screen = lock(&process.screen);
                    let before = screen.shown().map(|d| d.id);
                    let changed = screen.feed(&buffer[..n]);
                    let after = screen.shown().map(|d| d.id);
                    (changed, after.is_some() && after != before)
                };
                if let Some(notify) = on_change {
                    if changed {
                        notify();
                    }
                    if appeared {
                        announce_later(notify);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            // EIO once the program's side is closed (macOS, Linux).
            Err(_) => break,
        }
    }
}

/// Tells the interfaces again once a new dialog's reveal delay is over.
fn announce_later(notify: &ChangeListener) {
    let notify = Arc::clone(notify);
    let _ = std::thread::Builder::new()
        .name("mirador-hosted-reveal".into())
        .spawn(move || {
            std::thread::sleep(REVEAL_DELAY + Duration::from_millis(20));
            notify();
        });
}

fn write_all(writer: &mut Box<dyn Write + Send>, bytes: &[u8]) -> Result<(), HostedError> {
    writer
        .write_all(bytes)
        .and_then(|()| writer.flush())
        .map_err(|e| HostedError::Write(e.to_string()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A harmless program in place of `claude`: a shell script.
    fn script(id: &str, body: &str) -> Spawn {
        Spawn {
            session_id: id.to_string(),
            program: PathBuf::from("/bin/sh"),
            args: vec!["-c".to_string(), body.to_string()],
            cwd: std::env::temp_dir(),
            env: command::session_env([("PATH".to_string(), "/usr/bin:/bin".to_string())]),
        }
    }

    /// Waits up to 5 s for `check`.
    fn eventually(mut check: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if check() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn screen_has(hosted: &HostedSessions, id: &str, words: &str) -> bool {
        hosted
            .status(id)
            .is_some_and(|s| s.tail.iter().any(|line| line.contains(words)))
    }

    #[test]
    fn writes_reads_and_stops() {
        let changes = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&changes);
        let hosted = HostedSessions::new(Some(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })));
        let ended = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&ended);
        hosted.set_exit_listener(Arc::new(move |id: &str, _: &Exit| {
            lock(&sink).push(id.to_string())
        }));
        // Bracketed paste on, as Claude Code asks; then every line read is echoed back.
        let echo = "printf '\\033[?2004hpret\\n'; while IFS= read -r line; do printf 'recu:%s\\n' \"$line\"; done";
        hosted.start(script("cat-1", echo)).unwrap();
        assert!(hosted.is_running("cat-1"));
        assert!(matches!(
            hosted.start(script("cat-1", echo)),
            Err(HostedError::AlreadyRunning)
        ));
        assert!(eventually(|| screen_has(&hosted, "cat-1", "pret")));

        hosted.send("cat-1", "Bonjour Claude").unwrap();
        assert!(eventually(|| screen_has(&hosted, "cat-1", "recu:")));
        assert!(screen_has(&hosted, "cat-1", "Bonjour Claude"));
        hosted.interrupt("cat-1").unwrap();

        hosted.stop("cat-1", STOP_GRACE).unwrap();
        let status = hosted.status("cat-1").unwrap();
        assert!(!status.is_running());
        assert!(status.exit.as_ref().unwrap().by_mirador);
        assert_eq!(
            status.exit.unwrap().label(),
            "Session arrêtée depuis Mirador."
        );
        assert!(matches!(
            hosted.send("cat-1", "encore"),
            Err(HostedError::Exited)
        ));
        assert!(eventually(
            || lock(&ended).as_slice() == ["cat-1".to_string()]
        ));
        assert!(
            changes.load(Ordering::SeqCst) >= 2,
            "start and end announced"
        );
        assert!(hosted.running().is_empty());
        assert!(hosted.running_pids().is_empty());
        hosted.forget("cat-1");
        assert!(hosted.status("cat-1").is_none());
        assert!(matches!(
            hosted.interrupt("cat-1"),
            Err(HostedError::NotHosted)
        ));
    }

    #[test]
    fn lets_go_when_opened_elsewhere() {
        let hosted = HostedSessions::new(None);
        hosted.start(script("held-1", "sleep 30")).unwrap();
        let pids = hosted.running_pids();
        assert_eq!(pids.len(), 1);
        assert_eq!(pids[0].0, "held-1");
        assert!(pids[0].1.is_some());
        hosted.let_go("held-1", STOP_GRACE).unwrap();
        let exit = hosted.status("held-1").unwrap().exit.unwrap();
        assert!(exit.by_mirador && exit.taken_elsewhere);
        assert_eq!(
            exit.label(),
            "Conversation ouverte ailleurs : Mirador l’a lâchée."
        );
        assert!(matches!(
            hosted.let_go("none", STOP_GRACE),
            Err(HostedError::NotHosted)
        ));
    }

    #[test]
    fn a_dialog_waits_for_the_users_click() {
        let hosted = HostedSessions::new(None);
        // Claude Code's trust prompt, then what follows once Enter comes.
        let trust = "printf 'Accessing workspace:\\n\\nQuick safety check: Is this a project you created or one you trust?\\n\\n> 1. Yes, I trust this folder\\n  2. No, exit\\n'; read answer; printf '\\033[2J\\033[1;1Hconfiance accordee\\n'; sleep 30";
        hosted.start(script("trust-1", trust)).unwrap();
        assert!(eventually(|| hosted
            .status("trust-1")
            .is_some_and(
                |s| s.dialog.map(|d| d.kind) == Some(DialogKind::FolderTrust)
            )));
        let shown = hosted.status("trust-1").unwrap().dialog.unwrap();
        let listed = hosted.dialogs();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].session_id.as_str(), listed[0].dialog),
            ("trust-1", shown)
        );
        assert!(
            matches!(
                hosted.send("trust-1", "Bonjour"),
                Err(HostedError::DialogShown(_))
            ),
            "a message would answer the dialog"
        );
        assert!(
            screen_has(&hosted, "trust-1", "Quick safety check"),
            "nothing was written"
        );
        assert!(
            matches!(
                hosted.answer_dialog("trust-1", shown.id + 1_000, 0),
                Err(HostedError::DialogGone)
            ),
            "another dialog's card"
        );
        assert!(matches!(
            hosted.answer_dialog("trust-1", shown.id, 9),
            Err(HostedError::DialogGone)
        ));
        hosted.answer_dialog("trust-1", shown.id, 0).unwrap();
        assert!(
            matches!(
                hosted.answer_dialog("trust-1", shown.id, 0),
                Err(HostedError::DialogGone)
            ),
            "one key per dialog"
        );
        assert!(hosted.dialogs().is_empty(), "answered: out of the queue");
        assert!(eventually(|| screen_has(
            &hosted,
            "trust-1",
            "confiance accordee"
        )));
        assert_eq!(hosted.status("trust-1").unwrap().dialog, None);
        hosted.stop("trust-1", STOP_GRACE).unwrap();
    }

    #[test]
    fn a_program_that_ignores_the_hang_up_is_stopped_anyway() {
        let hosted = HostedSessions::new(None);
        hosted
            .start(script(
                "stubborn",
                "trap '' HUP; printf 'tetu\\n'; while :; do sleep 1; done",
            ))
            .unwrap();
        assert!(eventually(|| screen_has(&hosted, "stubborn", "tetu")));
        let started = Instant::now();
        hosted.stop("stubborn", Duration::from_millis(300)).unwrap();
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(!hosted.is_running("stubborn"));
    }

    #[test]
    fn an_exit_on_its_own_is_told() {
        let hosted = HostedSessions::new(None);
        hosted
            .start(script("quick", "printf 'au revoir\\n'; exit 3"))
            .unwrap();
        assert!(eventually(|| !hosted.is_running("quick")));
        let status = hosted.status("quick").unwrap();
        assert_eq!(
            status.exit.unwrap().label(),
            "Claude Code s’est arrêté (code 3)."
        );
        assert!(status.tail.iter().any(|l| l.contains("au revoir")));
    }

    #[test]
    fn mirador_quitting_stops_them_all() {
        let hosted = HostedSessions::new(None);
        hosted.start(script("a", "sleep 30")).unwrap();
        hosted.start(script("b", "sleep 30")).unwrap();
        assert_eq!(hosted.running().len(), 2);
        hosted.stop_all(STOP_GRACE);
        assert!(hosted.running().is_empty());
    }
}
