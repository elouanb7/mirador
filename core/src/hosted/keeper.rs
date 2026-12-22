//! The keeper of a hosted session: a small process of its own (`mirador-hook keeper`) that holds
//! the session's pseudo-terminal, so Claude Code goes on when Mirador quits or updates, and
//! Mirador takes it up again at its next start.
//!
//! - One keeper per session, out of Mirador's process group. It starts `claude` in a
//!   pseudo-terminal as Mirador did in its own process before, drains its output all the time
//!   (a full pty would block Claude Code) into a screen of its own, and listens on
//!   `<dir>/<session id>.sock`, a folder only the user can open.
//! - Mirador connects: it gets the screen as it stands (the escape codes that draw it again),
//!   then every byte Claude Code writes; what Mirador writes goes into the terminal. Nothing
//!   else travels: the hang-up and the hard stop are signals Mirador sends to Claude Code's
//!   process group itself, as before.
//! - `<dir>/<session id>.json` ([`Manifest`]) tells who is there: the session, its folder,
//!   Claude Code's pid, and once it ended, how. A session that ended while Mirador was closed
//!   leaves that file for Mirador's next start, which tells the chat and then removes it.
//! - A terminal of the user's ([`crate::terminals`]) is kept the same way, in a folder of its
//!   own: what is told on connecting is then everything it wrote lately, and Mirador sends
//!   frames ([`crate::terminals::frame`]), since its view may change size.
//! - The keeper writes nothing on its own and answers nothing: it only carries bytes.
//! - A keeper started by an older Mirador runs on from its own binary; the file's `protocol`
//!   tells whether this Mirador can talk to it.

use super::{Spawn, command, screen};
use crate::model::PermissionMode;
use crate::terminals::{History, Size, frame};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// What a keeper and Mirador say to each other; one more when that changes.
pub const PROTOCOL: u32 = 1;
/// `mirador-hook keeper --dir <dir>`.
pub const SUBCOMMAND: &str = "keeper";
/// The keeper's first line comes within this, or Mirador hosts the session itself.
const READY_WITHIN: Duration = Duration::from_secs(15);
/// Mirador not reading for this long is dropped, so Claude Code is never held up by it.
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
/// After Claude Code's end, what it wrote last is drained this long at most.
const LAST_OUTPUT: Duration = Duration::from_secs(2);
const MAX_SPAWN_BYTES: u64 = 4 * 1024 * 1024;

/// `<dir>/<session id>.json`: written by the keeper, read by Mirador.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub protocol: u32,
    pub session_id: String,
    pub cwd: PathBuf,
    /// Milliseconds.
    pub started_at: i64,
    /// Claude Code's: the leader of its process group, which gets the signals.
    pub pid: u32,
    pub keeper_pid: u32,
    /// The permission mode Claude Code was started in, when Mirador picked it.
    #[serde(default)]
    pub started_in: Option<PermissionMode>,
    /// `None` while Claude Code runs.
    #[serde(default)]
    pub ended: Option<Ended>,
}

/// How Claude Code ended, as its keeper saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    /// `None` when a signal stopped it.
    pub code: Option<u32>,
    /// Milliseconds.
    pub at: i64,
}

/// The keeper's one line on stdout, once Claude Code started or could not.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ready {
    Started { pid: u32 },
    Failed { error: String },
}

/// Why no keeper holds the session.
#[derive(Debug, PartialEq, Eq)]
pub enum LaunchError {
    /// The keeper ran, but Claude Code could not start: the user is told.
    Refused(String),
    /// The keeper itself is missing or answers nothing usable (an older `mirador-hook`):
    /// Mirador hosts the session in its own process instead.
    Unusable(String),
}

/// A session id is a UUID: it names files, so nothing else gets through.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn socket_path(dir: &Path, session_id: &str) -> PathBuf {
    dir.join(format!("{session_id}.sock"))
}

pub fn manifest_path(dir: &Path, session_id: &str) -> PathBuf {
    dir.join(format!("{session_id}.json"))
}

/// The folder, for the user alone: whoever can open a socket there can type into a session.
fn prepare_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// Written whole or not at all: a reader never finds half a file.
fn write_manifest(dir: &Path, manifest: &Manifest) -> std::io::Result<()> {
    let path = manifest_path(dir, &manifest.session_id);
    let partial = path.with_extension("json.partial");
    let text = serde_json::to_string_pretty(manifest).map_err(std::io::Error::other)?;
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, &path)
}

pub fn read_manifest(dir: &Path, session_id: &str) -> Option<Manifest> {
    let text = std::fs::read_to_string(manifest_path(dir, session_id)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Every session a keeper holds or held, as their files tell.
pub fn list(dir: &Path) -> Vec<Manifest> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<Manifest> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let id = name.strip_suffix(".json")?;
            valid_id(id).then(|| read_manifest(dir, id)).flatten()
        })
        .collect();
    found.sort_by_key(|m| m.started_at);
    found
}

/// The session's files go: its end was told.
pub fn remove(dir: &Path, session_id: &str) {
    let _ = std::fs::remove_file(manifest_path(dir, session_id));
    let _ = std::fs::remove_file(socket_path(dir, session_id));
}

pub fn connect(dir: &Path, session_id: &str) -> std::io::Result<UnixStream> {
    UnixStream::connect(socket_path(dir, session_id))
}

// MARK: - Mirador's side

/// Starts a keeper for `spawn` (`program keeper --dir <dir>`) and waits for its first line:
/// Claude Code's pid once it runs.
pub fn launch(program: &Path, dir: &Path, spawn: &Spawn) -> Result<u32, LaunchError> {
    let unusable = |e: &dyn std::fmt::Display| LaunchError::Unusable(e.to_string());
    let spec = serde_json::to_vec(spawn).map_err(|e| unusable(&e))?;
    let mut child = Command::new(program)
        .arg(SUBCOMMAND)
        .arg("--dir")
        .arg(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| unusable(&e))?;
    let written = child
        .stdin
        .take()
        .map(|mut stdin| stdin.write_all(&spec))
        .unwrap_or_else(|| Err(std::io::Error::other("no stdin")));
    let stdout = child.stdout.take();
    // The keeper outlives this call; its end is collected here, whenever it comes.
    let _ = std::thread::Builder::new()
        .name("mirador-keeper-reap".into())
        .spawn(move || {
            let _ = child.wait();
        });
    written.map_err(|e| unusable(&e))?;
    let stdout = stdout.ok_or_else(|| unusable(&"no stdout"))?;
    let (sender, receiver) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("mirador-keeper-ready".into())
        .spawn(move || {
            let mut line = String::new();
            let _ = BufReader::new(stdout).read_line(&mut line);
            let _ = sender.send(line);
        });
    let line = receiver
        .recv_timeout(READY_WITHIN)
        .map_err(|_| unusable(&"no answer"))?;
    match serde_json::from_str::<Ready>(line.trim()) {
        Ok(Ready::Started { pid }) => Ok(pid),
        Ok(Ready::Failed { error }) => Err(LaunchError::Refused(error)),
        Err(_) => Err(unusable(&format!("unexpected answer: {}", line.trim()))),
    }
}

// MARK: - The keeper's side

/// `mirador-hook keeper --dir <dir>`: reads the [`Spawn`] as JSON on stdin, starts it, answers
/// one line on stdout, then keeps the session until Claude Code ends. Returns the exit code.
pub fn run(dir: &Path) -> i32 {
    let mut input = String::new();
    let read = std::io::stdin()
        .take(MAX_SPAWN_BYTES)
        .read_to_string(&mut input);
    let spawn = match read
        .map_err(|e| e.to_string())
        .and_then(|_| serde_json::from_str::<Spawn>(&input).map_err(|e| e.to_string()))
    {
        Ok(spawn) => spawn,
        Err(error) => {
            reply(&Ready::Failed { error });
            return 2;
        }
    };
    // A session of its own: Mirador quitting, or the terminal it was started from closing
    // during development, leaves the keeper alone. It fails only for a group leader, which a
    // freshly started process is not.
    // SAFETY: setsid(2) changes this process's session; no memory is involved.
    unsafe {
        libc::setsid();
    }
    match Keeper::start(dir, spawn) {
        Ok(keeper) => {
            reply(&Ready::Started {
                pid: keeper.manifest.pid,
            });
            detach_stdio();
            keeper.serve();
            0
        }
        Err(error) => {
            reply(&Ready::Failed { error });
            1
        }
    }
}

fn reply(ready: &Ready) {
    let mut stdout = std::io::stdout().lock();
    if let Ok(line) = serde_json::to_string(ready) {
        let _ = writeln!(stdout, "{line}");
    }
    let _ = stdout.flush();
}

/// Mirador stops reading once the keeper answered: nothing more goes to its pipes.
fn detach_stdio() {
    let Ok(null) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/null")
    else {
        return;
    };
    use std::os::fd::AsRawFd;
    // SAFETY: dup2(2) on descriptors this process owns; `null` stays open until they are set.
    unsafe {
        for fd in 0..=2 {
            libc::dup2(null.as_raw_fd(), fd);
        }
    }
}

/// A keeper while Claude Code runs.
pub struct Keeper {
    dir: PathBuf,
    manifest: Manifest,
    listener: UnixListener,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    /// Kept open while it runs: closing it would hang the session up.
    master: Box<dyn portable_pty::MasterPty + Send>,
    is_terminal: bool,
}

/// What a Mirador that connects is told first.
enum Past {
    Screen(Box<vt100::Parser>),
    /// A terminal's.
    History(History),
}

impl Past {
    fn process(&mut self, bytes: &[u8]) {
        match self {
            Self::Screen(parser) => parser.process(bytes),
            Self::History(history) => history.push(bytes),
        }
    }

    fn retold(&self) -> Vec<u8> {
        match self {
            Self::Screen(parser) => snapshot(parser),
            Self::History(history) => history.read(None).bytes,
        }
    }
}

/// The pseudo-terminal, and the Mirador connections that follow it.
struct Shared {
    past: Past,
    clients: Vec<(u64, UnixStream)>,
    next_client: u64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Keeper {
    /// Listens on the session's socket, starts `spawn` in a new pseudo-terminal, writes the
    /// session's file. Errors go after « Claude Code n’a pas pu démarrer : » (`HostedError::Spawn`).
    pub fn start(dir: &Path, spawn: Spawn) -> Result<Self, String> {
        if !valid_id(&spawn.session_id) {
            return Err(tr!("Identifiant de session invalide.").to_string());
        }
        prepare_dir(dir).map_err(|e| e.to_string())?;
        let socket = socket_path(dir, &spawn.session_id);
        if socket.exists() {
            if UnixStream::connect(&socket).is_ok() {
                return Err(tr!("Cette session tourne déjà dans Mirador.").to_string());
            }
            // A keeper that died without cleaning up.
            let _ = std::fs::remove_file(&socket);
        }
        let listener = UnixListener::bind(&socket).map_err(|e| e.to_string())?;
        let started = Self::spawn(&spawn);
        let (child, reader, writer, master) = match started {
            Ok(parts) => parts,
            Err(error) => {
                let _ = std::fs::remove_file(&socket);
                return Err(error);
            }
        };
        let manifest = Manifest {
            protocol: PROTOCOL,
            session_id: spawn.session_id.clone(),
            cwd: spawn.cwd.clone(),
            started_at: crate::util::now_ms(),
            pid: child.process_id().unwrap_or(0),
            keeper_pid: std::process::id(),
            started_in: command::mode_in(&spawn.args),
            ended: None,
        };
        let keeper = Self {
            dir: dir.to_path_buf(),
            manifest,
            listener,
            child,
            reader,
            writer,
            master,
            is_terminal: spawn.terminal.is_some(),
        };
        write_manifest(dir, &keeper.manifest).map_err(|e| e.to_string())?;
        Ok(keeper)
    }

    #[allow(clippy::type_complexity)]
    fn spawn(
        spawn: &Spawn,
    ) -> Result<
        (
            Box<dyn portable_pty::Child + Send + Sync>,
            Box<dyn Read + Send>,
            Box<dyn Write + Send>,
            Box<dyn portable_pty::MasterPty + Send>,
        ),
        String,
    > {
        let pair = native_pty_system()
            .openpty(spawn.terminal.map_or(
                PtySize {
                    rows: screen::ROWS,
                    cols: screen::COLS,
                    pixel_width: 0,
                    pixel_height: 0,
                },
                Size::pty,
            ))
            .map_err(|e| e.to_string())?;
        let mut command = CommandBuilder::new(&spawn.program);
        command.args(&spawn.args);
        command.cwd(&spawn.cwd);
        command.env_clear();
        for (key, value) in &spawn.env {
            command.env(key, value);
        }
        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| e.to_string())?;
        // Only the child holds the terminal's other end: its output ends when it does.
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        Ok((child, reader, writer, pair.master))
    }

    /// Claude Code's pid.
    pub fn pid(&self) -> u32 {
        self.manifest.pid
    }

    /// Carries the bytes until Claude Code ends, then writes how it ended in the session's
    /// file, removes the socket and lets every connection go.
    pub fn serve(self) {
        let Self {
            dir,
            mut manifest,
            listener,
            mut child,
            mut reader,
            writer,
            master,
            is_terminal,
        } = self;
        let past = if is_terminal {
            Past::History(History::default())
        } else {
            let rows = std::num::NonZeroU16::new(screen::ROWS).expect("rows");
            let cols = std::num::NonZeroU16::new(screen::COLS).expect("cols");
            Past::Screen(Box::new(vt100::Parser::new(rows, cols, 0)))
        };
        let shared = Arc::new(Mutex::new(Shared {
            past,
            clients: Vec::new(),
            next_client: 0,
        }));
        let typed = Arc::new(Typed {
            writer: Mutex::new(writer),
            master: Mutex::new(master),
            is_terminal,
        });

        let (drained, drain_done) = mpsc::channel::<()>();
        let drain_shared = Arc::clone(&shared);
        let _ = std::thread::Builder::new()
            .name("mirador-keeper-drain".into())
            .spawn(move || {
                let mut buffer = [0u8; 8192];
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(n) => broadcast(&drain_shared, &buffer[..n]),
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        // EIO once the program's side is closed.
                        Err(_) => break,
                    }
                }
                let _ = drained.send(());
            });

        let accept_shared = Arc::clone(&shared);
        let accept_typed = Arc::clone(&typed);
        let _ = std::thread::Builder::new()
            .name("mirador-keeper-accept".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    welcome(stream, &accept_shared, &accept_typed);
                }
            });

        let status = child.wait();
        let _ = drain_done.recv_timeout(LAST_OUTPUT);
        manifest.ended = Some(Ended {
            code: match &status {
                Ok(status) if status.signal().is_none() => Some(status.exit_code()),
                _ => None,
            },
            at: crate::util::now_ms(),
        });
        // The file first: a connection that ends finds how the session did.
        let _ = write_manifest(&dir, &manifest);
        let _ = std::fs::remove_file(socket_path(&dir, &manifest.session_id));
        for (_, client) in lock(&shared).clients.drain(..) {
            let _ = client.shutdown(Shutdown::Both);
        }
        drop(typed);
    }
}

/// Where what Mirador sends goes.
struct Typed {
    writer: Mutex<Box<dyn Write + Send>>,
    /// Kept open with it: closing it would hang the program up.
    master: Mutex<Box<dyn portable_pty::MasterPty + Send>>,
    is_terminal: bool,
}

impl Typed {
    fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
        let mut writer = lock(&self.writer);
        writer.write_all(bytes).and_then(|()| writer.flush())
    }

    /// Bytes as they come from Mirador. False once nothing more can go through.
    fn take(&self, decoder: &mut frame::Decoder, bytes: &[u8]) -> bool {
        if !self.is_terminal {
            return self.write(bytes).is_ok();
        }
        let Some(frames) = decoder.push(bytes) else {
            return false;
        };
        frames.into_iter().all(|frame| match frame {
            frame::Frame::Input(bytes) => self.write(&bytes).is_ok(),
            frame::Frame::Resize(size) => {
                let _ = lock(&self.master).resize(size.pty());
                true
            }
        })
    }
}

/// What Claude Code wrote: into what the keeper retells, then to every Mirador connected. One that
/// cannot take it is dropped.
fn broadcast(shared: &Mutex<Shared>, bytes: &[u8]) {
    let mut shared = lock(shared);
    shared.past.process(bytes);
    shared.clients.retain_mut(|(_, client)| {
        let sent = client.write_all(bytes).is_ok();
        if !sent {
            let _ = client.shutdown(Shutdown::Both);
        }
        sent
    });
}

/// A Mirador connects: what it missed ([`Past`]), then the output from there on, under the same
/// lock so no byte is lost or doubled; what it writes goes into the terminal.
fn welcome(stream: UnixStream, shared: &Arc<Mutex<Shared>>, typed: &Arc<Typed>) {
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    let Ok(mut sending) = stream.try_clone() else {
        return;
    };
    let id = {
        let mut shared = lock(shared);
        if sending.write_all(&shared.past.retold()).is_err() {
            return;
        }
        let id = shared.next_client;
        shared.next_client += 1;
        shared.clients.push((id, sending));
        id
    };
    let shared = Arc::clone(shared);
    let typed = Arc::clone(typed);
    let _ = std::thread::Builder::new()
        .name("mirador-keeper-input".into())
        .spawn(move || {
            let mut stream = stream;
            let mut decoder = frame::Decoder::default();
            let mut buffer = [0u8; 8192];
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        if !typed.take(&mut decoder, &buffer[..n]) {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            lock(&shared).clients.retain(|(client, _)| *client != id);
        });
}

/// The escape codes that draw the screen again as it stands, its input modes (bracketed
/// paste) included.
pub fn snapshot(parser: &vt100::Parser) -> Vec<u8> {
    let screen = parser.screen();
    let mut bytes = Vec::new();
    if screen.alternate_screen() {
        bytes.extend_from_slice(b"\x1b[?1049h");
    }
    bytes.extend_from_slice(screen.state_formatted().as_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_uuids_name_files() {
        assert!(valid_id("6f1c2a4e-1b2c-4d5e-8f90-123456789abc"));
        for bad in ["", "../x", "a/b", "a.b", "a b", &"a".repeat(65)] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn the_snapshot_draws_the_same_screen() {
        let rows = std::num::NonZeroU16::new(screen::ROWS).unwrap();
        let cols = std::num::NonZeroU16::new(screen::COLS).unwrap();
        let mut original = vt100::Parser::new(rows, cols, 0);
        original.process(
            b"\x1b[?2004hligne une\r\n\x1b[1;31mrouge\x1b[0m\r\n> 1. Yes, I trust this folder\r\n\x1b[5;3Hici",
        );
        let mut copy = vt100::Parser::new(rows, cols, 0);
        copy.process(&snapshot(&original));
        assert_eq!(copy.screen().contents(), original.screen().contents());
        assert_eq!(
            copy.screen().cursor_position(),
            original.screen().cursor_position()
        );
        assert!(copy.screen().bracketed_paste());
        assert_eq!(
            copy.screen().cell(1, 0).map(|c| c.fgcolor()),
            original.screen().cell(1, 0).map(|c| c.fgcolor())
        );
    }

    #[test]
    fn manifests_are_listed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = Manifest {
            protocol: PROTOCOL,
            session_id: "abc-1".into(),
            cwd: "/tmp".into(),
            started_at: 5,
            pid: 42,
            keeper_pid: 43,
            started_in: Some(PermissionMode::FullAccess),
            ended: None,
        };
        write_manifest(dir.path(), &manifest).unwrap();
        std::fs::write(dir.path().join("broken.json"), "{").unwrap();
        assert_eq!(list(dir.path()), vec![manifest.clone()]);
        assert_eq!(read_manifest(dir.path(), "abc-1"), Some(manifest));
        remove(dir.path(), "abc-1");
        assert!(list(dir.path()).is_empty());
    }
}
