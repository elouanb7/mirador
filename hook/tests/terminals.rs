//! A terminal held by `mirador-hook keeper` goes on when Mirador lets go of it, and comes back
//! with what it wrote when Mirador starts again. A shell script stands in for the user's shell.
#![cfg(unix)]

use mirador_core::hosted::{Keeping, Spawn, command, keeper};
use mirador_core::terminals::{CLOSE_GRACE, Size, Terminals};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn mirador(dir: &Path) -> Terminals {
    let terminals = Terminals::new(None);
    terminals.keep_with(Keeping {
        program: PathBuf::from(env!("CARGO_BIN_EXE_mirador-hook")),
        dir: dir.to_path_buf(),
    });
    terminals
}

fn script(folder: &Path, body: &str) -> Spawn {
    Spawn {
        session_id: command::new_session_id(),
        program: PathBuf::from("/bin/sh"),
        // Interactive: what it runs gets the front of the terminal, as from the user's shell.
        args: vec!["-ic".to_string(), body.to_string()],
        cwd: folder.to_path_buf(),
        env: command::session_env([("PATH".to_string(), "/usr/bin:/bin".to_string())]),
        terminal: Some(Size { rows: 30, cols: 90 }),
    }
}

fn eventually(mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn wrote(terminals: &Terminals, id: &str, words: &str) -> bool {
    terminals
        .read(id, None)
        .is_ok_and(|output| String::from_utf8_lossy(&output.bytes).contains(words))
}

#[test]
fn a_kept_terminal_outlives_mirador_and_comes_back() {
    let (kept, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = mirador(kept.path());
    let id = first
        .start(script(
            folder.path(),
            "stty size; while read line; do echo \"got:$line\"; stty size; done",
        ))
        .unwrap();
    assert!(eventually(|| wrote(&first, &id, "30 90")));
    first.write(&id, b"one\r").unwrap();
    assert!(eventually(|| wrote(&first, &id, "got:one")));

    // Mirador quits; what its keeper holds goes on.
    first.on_quit(CLOSE_GRACE);
    drop(first);
    let second = mirador(kept.path());
    let back = second.list();
    assert_eq!(back.len(), 1);
    assert_eq!(
        (back[0].id.as_str(), back[0].is_running),
        (id.as_str(), true)
    );
    assert_eq!(back[0].folder, folder.path());
    assert!(eventually(|| wrote(&second, &id, "got:one")));

    let wide = Size {
        rows: 50,
        cols: 200,
    };
    second.resize(&id, wide).unwrap();
    second.write(&id, b"two\r").unwrap();
    assert!(eventually(
        || wrote(&second, &id, "got:two") && wrote(&second, &id, "50 200")
    ));

    second.close(&id, CLOSE_GRACE).unwrap();
    assert!(second.list().is_empty());
    assert!(eventually(|| keeper::list(kept.path()).is_empty()));
}

#[test]
fn closing_a_terminal_stops_what_runs_in_it() {
    let (kept, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let terminals = mirador(kept.path());
    // A command that does not care about the hang-up.
    let id = terminals
        .start(script(
            folder.path(),
            "/bin/sh -c 'trap \"\" HUP; echo $$ > pid; echo ready; while :; do sleep 1; done'; echo after",
        ))
        .unwrap();
    assert!(eventually(|| wrote(&terminals, &id, "ready")));
    let running = terminals.foreground(&id).unwrap_or_default();
    assert!(running.starts_with("sh -c"), "{running}");
    let pid = std::fs::read_to_string(folder.path().join("pid")).unwrap();
    terminals.close(&id, Duration::from_millis(300)).unwrap();
    assert!(eventually(|| {
        !std::process::Command::new("ps")
            .args(["-p", pid.trim()])
            .output()
            .unwrap()
            .status
            .success()
    }));
}
