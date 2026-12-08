//! The local socket: a Unix socket file on macOS and Linux, a named pipe on Windows.
//!
//! On Unix the socket lives in a folder only the user can open (0700); the socket file itself
//! is set to 0600.

use interprocess::local_socket::{
    GenericFilePath, GenericNamespaced, Listener, ListenerOptions, Name, Stream, prelude::*,
};
use std::io;

pub use interprocess::local_socket::Stream as LocalStream;

#[derive(Debug, thiserror::Error)]
pub enum ListenError {
    #[error("Mirador already listens on {0}")]
    AlreadyRunning(String),
    #[error("cannot listen on {address}: {source}")]
    Io {
        address: String,
        #[source]
        source: io::Error,
    },
}

fn name(address: &str) -> io::Result<Name<'_>> {
    if cfg!(windows) {
        address.to_ns_name::<GenericNamespaced>()
    } else {
        address.to_fs_name::<GenericFilePath>()
    }
}

/// Connects to Mirador. Fails at once when nothing listens (no socket file, no pipe).
pub fn connect(address: &str) -> io::Result<Stream> {
    Stream::connect(name(address)?)
}

/// Starts listening. Refuses when another Mirador answers on the same address, and removes a
/// socket file left behind by a Mirador that stopped.
pub fn listen(address: &str) -> Result<Listener, ListenError> {
    let io_error = |source| ListenError::Io {
        address: address.to_string(),
        source,
    };
    if connect(address).is_ok() {
        return Err(ListenError::AlreadyRunning(address.to_string()));
    }
    #[cfg(unix)]
    prepare_unix_path(address).map_err(io_error)?;
    let listener = ListenerOptions::new()
        .name(name(address).map_err(io_error)?)
        .create_sync()
        .map_err(io_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(address, std::fs::Permissions::from_mode(0o600))
            .map_err(io_error)?;
    }
    Ok(listener)
}

#[cfg(unix)]
fn prepare_unix_path(address: &str) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::path::Path::new(address);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        if !dir.exists() {
            std::fs::create_dir_all(dir)?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_fails_fast_when_nobody_listens() {
        let address = test_address("absent");
        let started = std::time::Instant::now();
        assert!(connect(&address).is_err());
        assert!(started.elapsed() < std::time::Duration::from_millis(500));
    }

    #[test]
    fn a_second_listener_is_refused() {
        let address = test_address("twice");
        let _first = listen(&address).unwrap();
        assert!(matches!(
            listen(&address),
            Err(ListenError::AlreadyRunning(_))
        ));
    }

    pub(crate) fn test_address(tag: &str) -> String {
        let unique = format!(
            "mirador-test-{tag}-{}-{}",
            std::process::id(),
            crate::util::now_ms()
        );
        if cfg!(windows) {
            unique
        } else {
            std::env::temp_dir()
                .join(format!("{unique}.sock"))
                .to_string_lossy()
                .into_owned()
        }
    }
}
