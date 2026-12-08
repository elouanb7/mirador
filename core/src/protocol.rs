//! Messages on the local socket: one JSON object per line, one exchange per connection.
//!
//! `mirador-hook` sends a `hook` message. For a permission request it then waits for `decision`
//! (printed as is on its stdout) or `release` (exit without output). `mirador-hook statusline`
//! sends `status_line` and gets no reply. Interfaces send `status`, `answer`, `ping` or
//! `detect` and get one reply.

use crate::answer::Answer;
use crate::model::{Channel, Snapshot, Workspace, WorkspaceStatus};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{self, BufRead, Write};

/// Longest line accepted, so a broken peer cannot fill the memory.
pub const MAX_LINE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Hook {
        /// The hook input, untouched.
        event: Value,
        /// `CLAUDE_CODE_ENTRYPOINT` seen by the hook (`claude-vscode`, `cli`…), when set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entrypoint: Option<String>,
        /// What the hook's environment tells about the app the session runs in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<crate::editors::HostEnv>,
    },
    /// From `mirador-hook statusline`: the `rate_limits` Claude Code gave the status line.
    /// No reply.
    StatusLine {
        rate_limits: Value,
    },
    Status,
    /// From a waiting `mirador-hook`, on its own connection: the request was answered in the
    /// editor (the approved command started). No reply.
    AnsweredInEditor,
    /// Each session's tokens and their API-equivalent cost, worded.
    Tokens,
    Answer {
        request_id: i64,
        answer: Answer,
        channel: Channel,
    },
    /// Re-reads the editors, Claude Code and the code folders; replies with the workspaces.
    Detect,
    SetWorkspaceStatus {
        id: i64,
        status: WorkspaceStatus,
    },
    SetWorkspacePinned {
        id: i64,
        pinned: bool,
    },
    /// Replaces the workspace's tags.
    SetWorkspaceTags {
        id: i64,
        tags: Vec<String>,
    },
    /// Reads, or replaces, the code folders scanned for repositories.
    ScanRoots {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set: Option<Vec<String>>,
    },
    Ping,
    /// `mirador pick`: runs the project picker of the app (its keys, its settings) on a
    /// request, and replies with each step's answer. Nothing is launched.
    PickProject {
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// What `mirador-hook` prints for Claude Code.
    Decision {
        output: Value,
    },
    /// No decision: the hook exits without output and the editor asks as usual.
    Release,
    Status {
        snapshot: Snapshot,
    },
    Tokens {
        /// Session id → « 1,2 M tokens · contexte 84 k · ≈ 412,30 $ au tarif de l'API ».
        sessions: std::collections::BTreeMap<String, String>,
    },
    Workspaces {
        workspaces: Vec<Workspace>,
    },
    ScanRoots {
        roots: Vec<String>,
    },
    Ok,
    Error {
        message: String,
    },
    Pong {
        version: String,
    },
    /// Lines to print as they are.
    Text {
        text: String,
    },
}

/// Reads one line and decodes it. `Ok(None)` when the peer closed before sending anything.
pub fn read_message<T, R>(reader: R) -> io::Result<Option<T>>
where
    T: for<'de> Deserialize<'de>,
    R: BufRead,
{
    let mut line = String::new();
    let read = reader.take(MAX_LINE_BYTES).read_line(&mut line)?;
    if read == 0 {
        return Ok(None);
    }
    if !line.ends_with('\n') && read as u64 >= MAX_LINE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too long",
        ));
    }
    serde_json::from_str(line.trim_end())
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn write_message<T: Serialize, W: Write>(mut writer: W, message: &T) -> io::Result<()> {
    let mut line = serde_json::to_vec(message).map_err(io::Error::other)?;
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::BufReader;

    #[test]
    fn messages_round_trip_as_lines() {
        let message = ClientMessage::Answer {
            request_id: 3,
            answer: Answer::Deny {
                message: Some("non".into()),
            },
            channel: Channel::Cli,
        };
        let mut buffer = Vec::new();
        write_message(&mut buffer, &message).unwrap();
        assert!(buffer.ends_with(b"\n"));
        let back: ClientMessage = read_message(BufReader::new(&buffer[..])).unwrap().unwrap();
        assert_eq!(back, message);
    }

    #[test]
    fn hook_message_shape_is_stable() {
        let message = ClientMessage::Hook {
            event: json!({"a": 1}),
            entrypoint: None,
            host: None,
        };
        assert_eq!(
            serde_json::to_value(&message).unwrap(),
            json!({"type": "hook", "event": {"a": 1}})
        );
    }

    #[test]
    fn empty_input_is_none_and_garbage_is_an_error() {
        let none: Option<ClientMessage> = read_message(BufReader::new(&b""[..])).unwrap();
        assert!(none.is_none());
        let bad: io::Result<Option<ClientMessage>> = read_message(BufReader::new(&b"{oops\n"[..]));
        assert!(bad.is_err());
    }
}
