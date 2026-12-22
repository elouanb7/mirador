//! The bench: the real core and the real commands behind the interface drawn in a browser, to
//! see and check a screen without a window, a tray icon, nor the user's own Mirador. For
//! development only (`--features bench`); `scripts/bench/run.mjs` starts it on invented data.
//!
//! It answers on 127.0.0.1 alone, to the page Vite serves (its proxy adds `HEADER`, which another
//! site cannot send). The commands that touch the windows, the updates or the system are left
//! out: the page answers them itself (`src/bench/bridge.ts`).

use crate::desktop::{self, Mirador};
use crate::*;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::test::{mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tauri::{WebviewWindow, WebviewWindowBuilder};

const HEADER: &str = "x-mirador-bench";
const PORT_ENV: &str = "MIRADOR_BENCH_PORT";
/// How long `/events` waits for something to say.
const EVENTS_WAIT: Duration = Duration::from_secs(20);
/// A page that left does not make the list grow for ever.
const EVENTS_KEPT: usize = 500;

/// An event's number, its name and what it carries.
type Event = (u64, String, serde_json::Value);

/// What the shell would send the windows, numbered: a page asks for what came after what it has.
#[derive(Default)]
struct Events {
    /// The last number, and the last events.
    list: Mutex<(u64, VecDeque<Event>)>,
    more: Condvar,
}

impl Events {
    fn push(&self, name: &str, payload: serde_json::Value) {
        let mut list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        list.0 += 1;
        let number = list.0;
        list.1.push_back((number, name.to_string(), payload));
        while list.1.len() > EVENTS_KEPT {
            list.1.pop_front();
        }
        self.more.notify_all();
    }

    /// The events after `seen`, once there is one or after a wait; and the last number.
    fn after(&self, seen: u64) -> serde_json::Value {
        let list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        let (list, _) = self
            .more
            .wait_timeout_while(list, EVENTS_WAIT, |l| l.0 <= seen)
            .unwrap_or_else(|e| e.into_inner());
        let events: Vec<_> = list
            .1
            .iter()
            .filter(|(number, ..)| *number > seen)
            .map(|(_, name, payload)| serde_json::json!({"name": name, "payload": payload}))
            .collect();
        serde_json::json!({"last": list.0, "events": events})
    }
}

/// Answers the page until the process is stopped.
pub fn serve() -> Result<(), Box<dyn std::error::Error>> {
    // Never the user's own data, sessions or copies.
    for name in [
        "MIRADOR_DATA_DIR",
        "MIRADOR_SOCKET",
        "MIRADOR_COPIES_DIR",
        "MIRADOR_KEPT_DIR",
        "CLAUDE_CONFIG_DIR",
    ] {
        if std::env::var_os(name).is_none() {
            return Err(format!("{name} is not set: start it with scripts/bench/run.mjs").into());
        }
    }
    // Nor the user's keys: the core's keychain is empty here, and forgets what it is given. The
    // services they open (Linear, the small models) are then never called.
    keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
    let port: u16 = std::env::var(PORT_ENV)?.parse()?;
    let events = Arc::new(Events::default());

    let (mirador, changes) = Mirador::start();
    if let Some(error) = &mirador.start_error {
        return Err(error.clone().into());
    }
    let app = mock_builder()
        .manage(mirador)
        .manage(dictation::Microphone::default())
        .invoke_handler(commands![])
        .build(mock_context(noop_assets()))?;
    let window = WebviewWindowBuilder::new(&app, desktop::MAIN, Default::default()).build()?;

    let handle = app.handle().clone();
    let pushed = Arc::clone(&events);
    std::thread::spawn(move || {
        while changes.recv().is_ok() {
            std::thread::sleep(Duration::from_millis(25));
            while changes.try_recv().is_ok() {}
            let state = handle.state::<Mirador>().state();
            if let Ok(state) = serde_json::to_value(state) {
                pushed.push(desktop::STATE_EVENT, state);
            }
        }
    });

    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("ready");
    for stream in listener.incoming().flatten() {
        let window = window.clone();
        let events = Arc::clone(&events);
        std::thread::spawn(move || {
            let _ = answer(stream, &window, &events);
        });
    }
    Ok(())
}

/// One request a connection: `/invoke/<command>` with its arguments, or `/events/<seen>`.
fn answer(
    stream: TcpStream,
    window: &WebviewWindow<MockRuntime>,
    events: &Events,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line.split(' ').nth(1).unwrap_or_default().to_string();
    let (mut length, mut from_page) = (0usize, false);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap_or(0),
            HEADER => from_page = true,
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    if !from_page {
        return respond(stream, 403, "text/plain", b"");
    }
    if let Some(seen) = path.strip_prefix("/events/") {
        let text = events.after(seen.parse().unwrap_or(0)).to_string();
        return respond(stream, 200, "application/json", text.as_bytes());
    }
    let Some(command) = path.strip_prefix("/invoke/") else {
        return respond(stream, 404, "text/plain", b"");
    };
    let url = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    let request = InvokeRequest {
        cmd: command.to_string(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: url.parse().expect("a valid address"),
        body: InvokeBody::Json(serde_json::from_slice(&body).unwrap_or_default()),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    match get_ipc_response(window, request) {
        Ok(InvokeResponseBody::Json(json)) => {
            respond(stream, 200, "application/json", json.as_bytes())
        }
        Ok(InvokeResponseBody::Raw(bytes)) => {
            respond(stream, 200, "application/octet-stream", &bytes)
        }
        Err(error) => respond(
            stream,
            500,
            "application/json",
            error.to_string().as_bytes(),
        ),
    }
}

fn respond(mut stream: TcpStream, status: u16, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status} -\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}
