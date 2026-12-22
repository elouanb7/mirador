//! What a session runs besides its own turn: the agents it started and the tasks it left running
//! in the background (commands, monitors), those at work first. For the panel of the chat, and
//! for « 3 agents, 1 commande » on a session's row.
//!
//! Nothing here supposes which tool the session is held with: its module reads its files
//! ([`crate::transcript::tasks`] for Claude Code) and gives [`SessionTask`]s; this one orders
//! and words them. Read only: nothing is stopped, sent or answered.

use crate::conversation::ChatMessage;
use crate::present;
use crate::transcript::tokens::short_count;
use std::cmp::Reverse;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

/// Ended tasks listed, the latest: a long session starts hundreds.
const ENDED_SHOWN: usize = 100;
/// Read of an output, from its end.
const OUTPUT_BYTES: u64 = 64 * 1024;
const OUTPUT_LINES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskKind {
    /// Another agent, with its own conversation.
    Agent,
    /// A command left running.
    Command,
    /// A command, or an address, whose every line wakes the agent.
    Monitor,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskState {
    AtWork,
    Done,
    Failed,
    /// By the user, or by the agent that started it.
    Stopped,
    /// The session ended before it: nothing tells how far it went.
    Lost,
}

/// An agent or a background task of a session.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionTask {
    /// The tool's own, stable: `b1x2y3z4w`, `a0123456789abcdef`.
    pub id: String,
    pub kind: TaskKind,
    /// What it is for, in the agent's words, else the command.
    pub title: String,
    /// « Explore · Opus 5.5 » for an agent, the command's first line for a command.
    pub detail: Option<String>,
    /// The whole command.
    pub command: Option<String>,
    pub state: TaskState,
    /// A command's, once ended, when it is told.
    pub exit_code: Option<i32>,
    /// Milliseconds; 0 when nothing tells. For an agent put back to work, its latest start.
    pub started_at: i64,
    /// When it ended; for a [`TaskState::Lost`] one, its last sign of life, if any.
    pub ended_at: Option<i64>,
    /// For an agent: the tokens its tool counts for it.
    pub tokens: Option<u64>,
    /// What it does now: an agent's latest tool and its target (« Lecture · src/main.rs »), what
    /// a monitor saw last. At work only.
    pub activity: Option<String>,
    /// The agent of this session that started it; `None`: the session itself.
    pub parent_id: Option<String>,
    pub parent_title: Option<String>,
}

impl SessionTask {
    pub fn is_at_work(&self) -> bool {
        self.state == TaskState::AtWork
    }

    /// « En cours », « Terminé », « Échec », « Échec · code 1 », « Arrêté », « Interrompu ».
    pub fn state_label(&self) -> String {
        match (self.state, self.exit_code) {
            (TaskState::AtWork, _) => tr!("En cours").to_string(),
            (TaskState::Done, _) => tr!("Terminé").to_string(),
            (TaskState::Failed, Some(code)) => tr!("Échec · code {0}", code),
            (TaskState::Failed, None) => tr!("Échec").to_string(),
            (TaskState::Stopped, _) => tr!("Arrêté").to_string(),
            (TaskState::Lost, _) => tr!("Interrompu").to_string(),
        }
    }

    /// How long it lasted, or has lasted so far: « 12 s », « 4 min »; `None` when it is not
    /// known.
    pub fn duration_label(&self, now: i64) -> Option<String> {
        let end = match self.state {
            TaskState::AtWork => now,
            TaskState::Lost => return None,
            _ => self.ended_at?,
        };
        (self.started_at > 0).then(|| lasted(end - self.started_at))
    }

    /// When, and how long: « En cours depuis 4 min », « Terminé il y a 12 min, en 3 min ».
    pub fn time_label(&self, now: i64) -> String {
        let lasted = self.duration_label(now);
        if self.state == TaskState::AtWork {
            return match lasted {
                Some(lasted) => tr!("En cours depuis {0}", lasted),
                None => self.state_label(),
            };
        }
        let ended = self.ended_at.map(|at| present::ago(now, at));
        match (self.state, ended, lasted) {
            (TaskState::Done, Some(ago), Some(lasted)) => tr!("Terminé {0}, en {1}", ago, lasted),
            (TaskState::Done, Some(ago), None) => tr!("Terminé {0}", ago),
            (TaskState::Failed, Some(ago), Some(lasted)) => {
                tr!("Échec {0}, après {1}", ago, lasted)
            }
            (TaskState::Failed, Some(ago), None) => tr!("Échec {0}", ago),
            (TaskState::Stopped, Some(ago), Some(lasted)) => {
                tr!("Arrêté {0}, après {1}", ago, lasted)
            }
            (TaskState::Stopped, Some(ago), None) => tr!("Arrêté {0}", ago),
            (TaskState::Lost, Some(ago), _) => tr!("Interrompu {0}", ago),
            (TaskState::Lost, None, _) if self.started_at > 0 => {
                tr!(
                    "Interrompu, commencé {0}",
                    present::ago(now, self.started_at)
                )
            }
            _ => self.state_label(),
        }
    }

    /// « 380 k tokens ».
    pub fn tokens_label(&self) -> Option<String> {
        self.tokens
            .filter(|tokens| *tokens > 0)
            .map(|tokens| tr!("{0} tokens", short_count(tokens)))
    }

    /// « Lancé par Revue du cœur », for what another agent started.
    pub fn parent_label(&self) -> Option<String> {
        self.parent_title
            .as_ref()
            .map(|title| tr!("Lancé par {0}", title))
    }
}

/// « 12 s », then as [`present::duration`].
fn lasted(ms: i64) -> String {
    match ms.max(0) / 1000 {
        secs @ 0..60 => format!("{} s", secs.max(1)),
        _ => present::duration(ms),
    }
}

/// How many are at work in a session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AtWork {
    pub agents: u32,
    pub commands: u32,
    pub monitors: u32,
    pub others: u32,
}

impl AtWork {
    pub fn of(tasks: &[SessionTask]) -> Self {
        let mut count = Self::default();
        for task in tasks.iter().filter(|task| task.is_at_work()) {
            *match task.kind {
                TaskKind::Agent => &mut count.agents,
                TaskKind::Command => &mut count.commands,
                TaskKind::Monitor => &mut count.monitors,
                TaskKind::Other => &mut count.others,
            } += 1;
        }
        count
    }

    pub fn total(&self) -> u32 {
        self.agents + self.commands + self.monitors + self.others
    }

    /// « 3 agents, 1 commande »; empty when nothing is at work.
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.agents > 0 {
            parts.push(trn!(self.agents, "{0} agent", "{0} agents"));
        }
        if self.commands > 0 {
            parts.push(trn!(self.commands, "{0} commande", "{0} commandes"));
        }
        if self.monitors > 0 {
            parts.push(trn!(self.monitors, "{0} surveillance", "{0} surveillances"));
        }
        if self.others > 0 {
            parts.push(trn!(self.others, "{0} autre tâche", "{0} autres tâches"));
        }
        parts.join(", ")
    }
}

/// The agents and the background tasks of a session.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionTasks {
    /// Those at work first, the latest started first, then those ended, the latest first.
    pub items: Vec<SessionTask>,
    pub at_work: AtWork,
    /// Ended ones too old to be in `items`.
    pub older: usize,
}

impl SessionTasks {
    pub fn arrange(mut tasks: Vec<SessionTask>) -> Self {
        let at_work = AtWork::of(&tasks);
        tasks.sort_by(|a, b| {
            let key = |task: &SessionTask| {
                let at = match task.state {
                    TaskState::AtWork => task.started_at,
                    _ => task.ended_at.unwrap_or(task.started_at),
                };
                (!task.is_at_work(), Reverse(at))
            };
            key(a).cmp(&key(b)).then_with(|| a.id.cmp(&b.id))
        });
        let shown = at_work.total() as usize + ENDED_SHOWN;
        let older = tasks.len().saturating_sub(shown);
        tasks.truncate(shown);
        Self {
            items: tasks,
            at_work,
            older,
        }
    }

    /// « 45 plus anciens »; `None` when every one is listed.
    pub fn older_label(&self) -> Option<String> {
        (self.older > 0).then(|| trn!(self.older, "{0} plus ancien", "{0} plus anciens"))
    }
}

/// What a task did.
#[derive(Debug, Clone, PartialEq)]
pub enum TaskContent {
    /// An agent's conversation, oldest first.
    Messages(Vec<ChatMessage>),
    Output(TaskOutput),
}

/// The end of what a command printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskOutput {
    /// Plain text; empty when it printed nothing.
    pub text: String,
    /// There was more before it.
    pub cut: bool,
    /// The file is no longer there, or cannot be read.
    pub missing: bool,
}

impl TaskOutput {
    /// Said beside the output, or in its place; `None` when the whole of it is there.
    pub fn note(&self, at_work: bool) -> Option<String> {
        let note = match (self.missing, self.text.is_empty()) {
            (true, _) => tr!("La sortie n’est plus sur cet ordinateur."),
            (_, true) if at_work => tr!("Rien d’affiché pour l’instant."),
            (_, true) => tr!("La commande n’a rien affiché."),
            _ if self.cut => tr!("Seule la fin de la sortie est affichée."),
            _ => return None,
        };
        Some(note.to_string())
    }

    /// The last lines of `file`, as a terminal would leave them.
    pub fn read(file: &mut File) -> io::Result<Self> {
        let size = file.metadata()?.len();
        let from = size.saturating_sub(OUTPUT_BYTES);
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.take(OUTPUT_BYTES).read_to_end(&mut bytes)?;
        let mut rest: &[u8] = &bytes;
        if from > 0 {
            // The line it starts in is cut: it goes, unless there is no other.
            let next = memchr::memchr(b'\n', rest).map_or(0, |i| i + 1);
            if next < rest.len() {
                rest = &rest[next..];
            }
            // Nor half a character.
            while rest.first().is_some_and(|b| b & 0b1100_0000 == 0b1000_0000) {
                rest = &rest[1..];
            }
        }
        let text = plain(&String::from_utf8_lossy(rest));
        let text = text.trim_end();
        let lines: Vec<&str> = text.lines().collect();
        let skipped = lines.len().saturating_sub(OUTPUT_LINES);
        Ok(Self {
            text: lines[skipped..].join("\n"),
            cut: from > 0 || skipped > 0,
            missing: false,
        })
    }
}

/// `text` without a terminal's codes (colors, moves, titles, links). A line written over
/// itself (a progress bar) keeps its last state.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut line = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => skip_code(&mut chars),
            '\n' => {
                out.push('\n');
                line = out.len();
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\r' if chars.peek().is_some() => out.truncate(line),
            '\u{8}' if out.len() > line => {
                out.pop();
            }
            '\t' => out.push('\t'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// After an escape character: the rest of its code.
fn skip_code(chars: &mut std::iter::Peekable<std::str::Chars>) {
    match chars.peek() {
        // `ESC[1;32m`: up to a letter or one of `@[\]^_`{|}~`.
        Some('[') => {
            chars.next();
            while let Some(c) = chars.next_if(|c| !c.is_control()) {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
        // `ESC]0;title BEL`, `ESC]8;;address ESC\`: up to its end mark, on the same line.
        Some(']' | 'P' | '_' | '^' | 'X') => {
            chars.next();
            while let Some(c) = chars.next_if(|c| *c != '\n') {
                if c == '\u{7}' {
                    break;
                }
                if c == '\u{1b}' {
                    chars.next_if_eq(&'\\');
                    break;
                }
            }
        }
        // `ESC(B`: a character set.
        Some('(' | ')' | '*' | '+' | '#' | '%') => {
            chars.next();
            chars.next_if(|c| !c.is_control());
        }
        _ => {
            chars.next_if(|c| !c.is_control());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const MINUTE: i64 = 60_000;
    const NOW: i64 = 1_000 * MINUTE;

    fn task(id: &str, kind: TaskKind, state: TaskState, started: i64, ended: i64) -> SessionTask {
        SessionTask {
            id: id.into(),
            kind,
            title: id.into(),
            detail: None,
            command: None,
            state,
            exit_code: None,
            started_at: NOW - started * MINUTE,
            ended_at: (ended > 0).then(|| NOW - ended * MINUTE),
            tokens: None,
            activity: None,
            parent_id: None,
            parent_title: None,
        }
    }

    #[test]
    fn those_at_work_come_first_then_the_latest_ended() {
        use TaskKind::*;
        use TaskState::*;
        let tasks = SessionTasks::arrange(vec![
            task("old", Command, Done, 90, 80),
            task("lost", Command, Lost, 30, 0),
            task("long", Agent, AtWork, 60, 0),
            task("recent", Agent, Failed, 50, 5),
            task("new", Command, AtWork, 2, 0),
            task("watch", Monitor, AtWork, 1, 0),
        ]);
        let ids: Vec<&str> = tasks.items.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["watch", "new", "long", "recent", "lost", "old"]);
        assert_eq!(tasks.at_work.total(), 3);
        assert_eq!(tasks.at_work.label(), "1 agent, 1 commande, 1 surveillance");
        assert_eq!(tasks.older_label(), None);
        let many = (1..=ENDED_SHOWN as i64 + 2)
            .map(|n| task(&format!("b{n}"), Command, Done, n + 1, n))
            .chain([task("now", Agent, AtWork, 1, 0)])
            .collect();
        let tasks = SessionTasks::arrange(many);
        assert_eq!(tasks.items.len(), ENDED_SHOWN + 1);
        assert_eq!(tasks.older_label().as_deref(), Some("2 plus anciens"));
        assert_eq!(super::AtWork::default().label(), "");
    }

    #[test]
    fn says_when_and_how_long() {
        use TaskKind::Command;
        use TaskState::*;
        let label =
            |state, started, ended| task("b", Command, state, started, ended).time_label(NOW);
        assert_eq!(label(AtWork, 4, 0), "En cours depuis 4 min");
        assert_eq!(label(Done, 15, 12), "Terminé il y a 12 min, en 3 min");
        assert_eq!(label(Failed, 15, 12), "Échec il y a 12 min, après 3 min");
        assert_eq!(label(Stopped, 15, 12), "Arrêté il y a 12 min, après 3 min");
        assert_eq!(label(Lost, 15, 12), "Interrompu il y a 12 min");
        assert_eq!(label(Lost, 15, 0), "Interrompu, commencé il y a 15 min");
        let mut short = task("b", Command, Failed, 1, 1);
        short.ended_at = Some(short.started_at + 12_400);
        short.exit_code = Some(2);
        assert_eq!(short.duration_label(NOW).as_deref(), Some("12 s"));
        assert_eq!(short.state_label(), "Échec · code 2");
        short.started_at = 0;
        assert_eq!(short.duration_label(NOW), None);
        let mut agent = task("a", TaskKind::Agent, Done, 9, 3);
        agent.tokens = Some(380_213);
        agent.parent_title = Some("Revue".into());
        assert_eq!(agent.tokens_label().as_deref(), Some("380\u{a0}k tokens"));
        assert_eq!(agent.parent_label().as_deref(), Some("Lancé par Revue"));
    }

    fn output(bytes: &[u8]) -> TaskOutput {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(bytes).unwrap();
        TaskOutput::read(&mut file).unwrap()
    }

    #[test]
    fn an_output_reads_as_a_terminal_leaves_it() {
        let shown = output(
            b"\x1b[1;32mok\x1b[0m a.rs\r\n10%\r50%\r100%\n\x1b]0;title\x07\x1b]8;;http://x\x1b\\link\
              \x1b]8;;\x1b\\\nab\x08c\x1b(B\n\n",
        );
        assert_eq!(shown.text, "ok a.rs\n100%\nlink\nac");
        assert!(!shown.cut);
        assert_eq!(shown.note(true), None);
        let nothing = output(b"");
        assert_eq!(
            nothing.note(true).as_deref(),
            Some("Rien d’affiché pour l’instant.")
        );
        assert_eq!(
            nothing.note(false).as_deref(),
            Some("La commande n’a rien affiché.")
        );
    }

    #[test]
    fn a_long_output_keeps_its_end_in_whole_characters() {
        let lines: String = (0..500).map(|n| format!("ligne {n}\n")).collect();
        let shown = output(lines.as_bytes());
        assert_eq!(shown.text.lines().count(), OUTPUT_LINES);
        assert!(shown.text.ends_with("ligne 499"));
        assert!(shown.cut && shown.note(false).is_some());
        // One endless line of 2-byte characters: cut, never in the middle of one.
        let shown = output("é".repeat(OUTPUT_BYTES as usize).as_bytes());
        assert!(shown.cut && shown.text.chars().all(|c| c == 'é'));
        let odd = format!("x{}", "é".repeat(OUTPUT_BYTES as usize));
        assert!(output(odd.as_bytes()).text.chars().all(|c| c == 'é'));
        // Not text at all: still text.
        assert!(output(&[0xff, 0xfe, b'a', b'\n']).text.ends_with('a'));
    }
}
