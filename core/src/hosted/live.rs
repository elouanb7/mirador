//! The mode, the model, the effort and Ultracode of a session running here, changed on the user's
//! click while Claude works: what the user would do in the terminal, for this session only (the
//! defaults of Claude Code stay as they are).
//!
//! - The mode: ⇧⇥, which goes round Claude Code's modes; the line under its input box tells which
//!   one is on.
//! - The model and the effort: the screen of `/model`, where `s` applies « to use this session
//!   only » (`/model opus`, typed, would also become the default of every session).
//! - Ultracode: `/effort ultracode`, for the session only.
//!
//! Every key is sent only once the screen shows what it is meant for: on a permission request, the
//! same ⇧⇥ allows it, along with every edit of the session. **Mirador answers no request here**,
//! even one that comes between the look and the key: a character is typed in the input box first.
//! As long as the box holds one, Claude Code gives its requests no key (« Send or clear your message
//! to answer ») and ⇧⇥ only changes the mode; the character goes once the mode is read back.
//! Likewise, `/model` typed in the box keeps a request waiting, and its screen covers it.
//!
//! Read in Claude Code 2.1.355. A screen worded otherwise is not recognised: nothing more is typed,
//! and the change fails with a sentence. `cargo test -p mirador-core --test live_change -- --ignored`
//! tries it all against the `claude` of this machine, without an account.

use super::HostedError;
use super::input::{self, ENTER, ESCAPE};
use crate::model::PermissionMode;
use std::time::Duration;

const NEXT_MODE: &[u8] = b"\x1b[Z";
const UP: &[u8] = b"\x1b[A";
const DOWN: &[u8] = b"\x1b[B";
const RIGHT: &[u8] = b"\x1b[C";
const LEFT: &[u8] = b"\x1b[D";
pub(super) const BACKSPACE: u8 = 0x7f;
/// Typed in the input box while the mode changes. No request has a use for it.
const HOLD: &str = ".";

/// Between two looks at the screen.
const LOOK: Duration = Duration::from_millis(15);
/// For a key to show.
pub(super) const KEY: Duration = Duration::from_millis(1_500);
/// For a screen to open.
const SCREEN: Duration = Duration::from_secs(4);
/// Moves in a list, at most: more than Claude Code has models, efforts or modes.
const MOVES: usize = 16;

/// The efforts of Claude Code's screen, lowest first, as it names them there in lowercase.
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The terminal a change is made in: Mirador's own, or a stand-in in the tests.
pub trait Terminal {
    /// The screen's text, one line per row.
    fn text(&self) -> String;
    /// The program takes a pasted text whole.
    fn takes_paste(&self) -> bool;
    fn write(&self, bytes: &[u8]) -> Result<(), HostedError>;
    fn pause(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// What the screen of `/model` is asked for; `None`: left as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Picked<'a> {
    /// `opus`, as `chat_tools::compose::models` names it.
    pub model: Option<&'a str>,
    /// `xhigh`.
    pub effort: Option<&'a str>,
}

/// Puts the session in `target`. `full_access`: it was started in « Accès complet », which is then
/// one of the modes ⇧⇥ goes through. Claude Code offers it to no other session: asking for it then
/// types nothing.
pub fn change_mode(
    terminal: &impl Terminal,
    target: PermissionMode,
    full_access: bool,
) -> Result<(), HostedError> {
    let now = ready(terminal)?;
    if now == target {
        return Ok(());
    }
    let full_access = full_access || now == PermissionMode::FullAccess;
    if presses(now, target, full_access).is_none() {
        return Err(HostedError::ModeNotOffered(target.label()));
    }
    hold(terminal)?;
    let changed = go_round(terminal, now, target, full_access);
    release(terminal)?;
    if changed? {
        Ok(())
    } else {
        Err(HostedError::ModeNotOffered(target.label()))
    }
}

/// ⇧⇥ from `from` to `target`, [`HOLD`] in the input box all along. False when it is not among the
/// modes Claude Code goes through.
fn go_round(
    terminal: &impl Terminal,
    from: PermissionMode,
    target: PermissionMode,
    full_access: bool,
) -> Result<bool, HostedError> {
    // All at once: Claude Code goes through the modes in between without working in them.
    let mut keys = presses(from, target, full_access).unwrap_or(1);
    let mut now = from;
    for _ in 0..MOVES {
        // The character is still there: no request can take the key.
        if settled_draft(terminal).as_deref() != Some(HOLD) {
            return Ok(false);
        }
        terminal.write(&NEXT_MODE.repeat(keys))?;
        let moved = wait(terminal, KEY, |text| {
            mode_shown(text).filter(|mode| *mode != now)
        });
        now = settled_mode(terminal).or(moved).unwrap_or(now);
        if now == target {
            return Ok(true);
        }
        // Once round, or a key without effect: it is not there.
        if keys == 1 && now == from {
            return Ok(false);
        }
        // A mode is missing (the settings turn it off) or one more is there: one at a time.
        keys = 1;
    }
    Ok(false)
}

/// Applies `picked` on the screen of `/model`, for this session only.
pub fn change_model(terminal: &impl Terminal, picked: Picked) -> Result<(), HostedError> {
    ready(terminal)?;
    run_command(terminal, "/model")?;
    if wait(terminal, SCREEN, Picker::read).is_none() {
        withdraw(terminal, "/model")?;
        return Err(HostedError::UnknownScreen);
    }
    match pick(terminal, picked) {
        Ok(()) => Ok(()),
        Err(error) => {
            close_picker(terminal)?;
            Err(error)
        }
    }
}

/// Turns Ultracode on or off, for this session only.
pub fn change_ultracode(terminal: &impl Terminal, on: bool) -> Result<(), HostedError> {
    ready(terminal)?;
    let (command, answer) = if on {
        ("/effort ultracode", "Ultracode on")
    } else {
        ("/effort ultracode off", "Ultracode off")
    };
    run_command(terminal, command)?;
    let answered = wait(terminal, SCREEN, |text| {
        (text.contains(answer) && draft(text).as_deref() != Some(command)).then_some(())
    });
    if answered.is_some() {
        return Ok(());
    }
    withdraw(terminal, command)?;
    Err(HostedError::UnknownScreen)
}

// MARK: - Keys, each after a look

/// Looks at the screen until `read` finds what it waits for.
pub(super) fn wait<T>(
    terminal: &impl Terminal,
    time: Duration,
    read: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    let looks = time.as_millis() / LOOK.as_millis();
    for _ in 0..looks {
        if let Some(found) = read(&terminal.text()) {
            return Some(found);
        }
        terminal.pause(LOOK);
    }
    read(&terminal.text())
}

/// The mode on, once Claude Code shows its empty input box: neither a request nor another screen.
fn ready(terminal: &impl Terminal) -> Result<PermissionMode, HostedError> {
    wait(terminal, KEY, |text| {
        draft(text)?;
        mode_shown(text).filter(|_| Picker::read(text).is_none())
    })
    .ok_or(HostedError::NotReady)
}

/// Types [`HOLD`] in the input box and sees it there.
fn hold(terminal: &impl Terminal) -> Result<(), HostedError> {
    type_in_box(terminal, HOLD)
}

/// Takes [`HOLD`] away: a request that came meanwhile gets the keyboard back, unanswered.
fn release(terminal: &impl Terminal) -> Result<(), HostedError> {
    withdraw(terminal, HOLD)
}

/// Types `text`, alone in the input box. A request that came first takes no letter: the text shows
/// nowhere, and nothing more is typed.
fn type_in_box(terminal: &impl Terminal, text: &str) -> Result<(), HostedError> {
    terminal.write(&input::message_bytes(text, &[], terminal.takes_paste())?)?;
    if wait(terminal, KEY, |screen| {
        (draft(screen)? == text).then_some(())
    })
    .is_some()
    {
        return Ok(());
    }
    withdraw(terminal, text)?;
    Err(HostedError::NotReady)
}

/// Erases `text` from the end of the input box, if it is there.
fn withdraw(terminal: &impl Terminal, text: &str) -> Result<(), HostedError> {
    for _ in 0..3 {
        if !settled_draft(terminal).is_some_and(|draft| draft.ends_with(text)) {
            return Ok(());
        }
        terminal.write(&vec![BACKSPACE; text.chars().count()])?;
        wait(terminal, KEY, |screen| {
            (!draft(screen).is_some_and(|draft| draft.ends_with(text))).then_some(())
        });
    }
    if settled_draft(terminal).is_some_and(|draft| draft.ends_with(text)) {
        return Err(HostedError::UnknownScreen);
    }
    Ok(())
}

/// Types a command of Claude Code, sees it whole in the input box, then ↩.
fn run_command(terminal: &impl Terminal, command: &str) -> Result<(), HostedError> {
    type_in_box(terminal, command)?;
    terminal.write(ENTER)
}

/// What `read` finds once it stays the same: Claude Code draws in several strokes, and a screen half
/// drawn reads as another one.
fn settled<T: PartialEq>(terminal: &impl Terminal, read: impl Fn(&str) -> T) -> T {
    let mut last = read(&terminal.text());
    let mut same = 0;
    for _ in 0..60 {
        terminal.pause(LOOK);
        let now = read(&terminal.text());
        same = if now == last { same + 1 } else { 0 };
        last = now;
        if same >= 5 {
            break;
        }
    }
    last
}

fn settled_mode(terminal: &impl Terminal) -> Option<PermissionMode> {
    settled(terminal, mode_shown)
}

fn settled_draft(terminal: &impl Terminal) -> Option<String> {
    settled(terminal, draft)
}

/// On the screen of `/model`, open: the model's row, the effort, then `s`.
fn pick(terminal: &impl Terminal, picked: Picked) -> Result<(), HostedError> {
    let picker = || wait(terminal, KEY, Picker::read).ok_or(HostedError::UnknownScreen);
    if let Some(alias) = picked.model {
        let row = picker()?
            .row_of(alias)
            .ok_or_else(|| HostedError::ModelNotOffered(alias.to_string()))?;
        for _ in 0..MOVES {
            let on = picker()?.on;
            if on == row {
                break;
            }
            terminal.write(if on < row { DOWN } else { UP })?;
            wait(terminal, KEY, |text| {
                Picker::read(text).filter(|p| p.on != on)
            })
            .ok_or(HostedError::UnknownScreen)?;
        }
        if picker()?.on != row {
            return Err(HostedError::UnknownScreen);
        }
    }
    if let Some(level) = picked.effort {
        let unknown = || HostedError::EffortNotOffered;
        let rank = EFFORTS
            .iter()
            .position(|e| *e == level)
            .ok_or_else(unknown)?;
        for _ in 0..MOVES {
            let now = picker()?.effort.ok_or_else(unknown)?;
            if now == rank {
                break;
            }
            terminal.write(if now < rank { RIGHT } else { LEFT })?;
            wait(terminal, KEY, |text| {
                Picker::read(text).filter(|p| p.effort != Some(now))
            })
            .ok_or_else(unknown)?;
        }
        if picker()?.effort != Some(rank) {
            return Err(unknown());
        }
    }
    picker()?;
    terminal.write(b"s")?;
    // Another model than the conversation's: « Switch model? », its « Yes » highlighted.
    for _ in 0..3 {
        wait(terminal, KEY, |text| {
            (confirms_switch(text) || (!is_open(text) && draft(text).is_some())).then_some(())
        });
        match settled(terminal, |text| (is_open(text), confirms_switch(text))) {
            (false, _) => return Ok(()),
            (true, true) => terminal.write(ENTER)?,
            (true, false) => return Err(HostedError::UnknownScreen),
        }
    }
    Err(HostedError::UnknownScreen)
}

/// One of `/model`'s own screens.
fn is_open(text: &str) -> bool {
    Picker::read(text).is_some() || asks_to_switch(text)
}

/// Échap, only on `/model`'s own screens: elsewhere it would interrupt Claude, or refuse a request.
fn close_picker(terminal: &impl Terminal) -> Result<(), HostedError> {
    for _ in 0..3 {
        if !settled(terminal, is_open) {
            break;
        }
        terminal.write(ESCAPE)?;
        wait(terminal, KEY, |text| (!is_open(text)).then_some(()));
    }
    Ok(())
}

// MARK: - The modes ⇧⇥ goes through

/// How many ⇧⇥ from `from` to `to`; `None`: never reached. Claude Code leaves « Auto » out when the
/// settings turn it off: too many keys then, which land on a mode no freer than the ones asked for.
fn presses(from: PermissionMode, to: PermissionMode, full_access: bool) -> Option<usize> {
    use PermissionMode::{AcceptEdits, Auto, FullAccess, Plan, Supervised};
    let round: &[PermissionMode] = if full_access {
        &[Supervised, AcceptEdits, Plan, FullAccess, Auto]
    } else {
        &[Supervised, AcceptEdits, Plan, Auto]
    };
    let at = |mode| round.iter().position(|m| *m == mode);
    Some((at(to)? + round.len() - at(from)?) % round.len())
}

// MARK: - Reading the screen

/// The lines that hold something, without their trailing spaces.
pub(super) fn lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect()
}

/// A rule of the input box: `─` from one side to the other, a word in it at times (« ultracode »).
pub(super) fn is_rule(line: &str) -> bool {
    let line = line.trim();
    let drawn = line.chars().filter(|c| *c == '─').count();
    line.starts_with('─') && line.ends_with('─') && drawn > 20 && drawn * 2 > line.chars().count()
}

/// Where the input box is: the lines of its two rules, the last ones of the screen.
fn input_box(lines: &[&str]) -> Option<(usize, usize)> {
    let below = lines.iter().rposition(|line| is_rule(line))?;
    let above = lines[..below].iter().rposition(|line| is_rule(line))?;
    // Under it, Claude Code's few lines (the mode, a status line of the user's).
    let is_last = lines.len() - below <= 8;
    let prompt = lines.get(above + 1)?.trim_start().starts_with('❯');
    (is_last && prompt && below > above + 1).then_some((above, below))
}

/// What the input box holds; `None` when the screen shows none (a request has the keyboard, or
/// another screen).
pub(super) fn draft(text: &str) -> Option<String> {
    let lines = lines(text);
    let (above, below) = input_box(&lines)?;
    let typed = lines[above + 1..below].join("\n");
    let typed = typed.trim_start().strip_prefix('❯')?;
    Some(typed.replace('\u{a0}', " ").trim().to_string())
}

/// The mode told under the input box.
fn mode_shown(text: &str) -> Option<PermissionMode> {
    let lines = lines(text);
    let (_, below) = input_box(&lines)?;
    let words = lines[below + 1..].join("\n").to_lowercase();
    [
        ("manual mode on", PermissionMode::Supervised),
        ("accept edits on", PermissionMode::AcceptEdits),
        ("plan mode on", PermissionMode::Plan),
        ("auto mode on", PermissionMode::Auto),
        ("bypass permissions on", PermissionMode::FullAccess),
    ]
    .into_iter()
    .find_map(|(told, mode)| words.contains(told).then_some(mode))
}

/// The screen of `/model`.
#[derive(Debug, PartialEq, Eq)]
struct Picker {
    /// The rows, in order: a name (« Opus »), then what it says of it.
    rows: Vec<(String, String)>,
    /// The highlighted one.
    on: usize,
    /// Its rank in [`EFFORTS`]; `None` for a model without.
    effort: Option<usize>,
}

impl Picker {
    /// `None` when the screen is another one, or offers no choice « for this session only ».
    fn read(text: &str) -> Option<Self> {
        let lines = lines(text);
        let title = lines
            .iter()
            .rposition(|line| line.trim() == "Select model")?;
        let shown = &lines[title + 1..];
        let keys = shown
            .iter()
            .position(|line| line.contains("s to use this session only"))?;
        // Nothing under it: the screen is not a memory of an earlier one.
        if shown.len() > keys + 2 {
            return None;
        }
        let (mut rows, mut on, mut effort) = (Vec::new(), None, None);
        for line in &shown[..keys] {
            let line = line.trim();
            let marked = line.strip_prefix('❯');
            if let Some(row) = row(marked.unwrap_or(line).trim_start()) {
                if marked.is_some() {
                    on = Some(rows.len());
                }
                rows.push(row);
            } else if line.contains("to adjust") {
                effort = effort_shown(line);
            }
        }
        Some(Self {
            on: on?,
            rows,
            effort,
        })
    }

    /// The row of a model: the one of its own name first (« Opus »), one that starts with it, else
    /// the default one when it is that model (« currently Opus 5.6 »).
    fn row_of(&self, alias: &str) -> Option<usize> {
        let find = |test: &dyn Fn(&str, &str) -> bool| {
            self.rows
                .iter()
                .position(|(name, about)| test(&name.to_lowercase(), &about.to_lowercase()))
        };
        let longer = format!("{alias} ");
        find(&|name, _| name == alias)
            .or_else(|| find(&|name, _| name.starts_with(&longer) && !name.contains("plan")))
            .or_else(|| find(&|name, about| name.starts_with("default") && about.contains(alias)))
    }
}

/// « Opus » and its line, in « 2. Opus ✔                 Opus 5.6 · For complex work ».
fn row(line: &str) -> Option<(String, String)> {
    let (number, rest) = line.split_once(". ")?;
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (name, about) = rest.trim_start().split_once("  ").unwrap_or((rest, ""));
    let name = name.trim().trim_end_matches('✔').trim_end();
    (!name.is_empty()).then(|| (name.to_string(), about.trim().to_string()))
}

/// The rank in « ◐ Medium effort (default) ←/→ to adjust ».
fn effort_shown(line: &str) -> Option<usize> {
    let words: Vec<String> = line.split_whitespace().map(str::to_lowercase).collect();
    let at = words.iter().position(|word| word == "effort")?;
    let level = words.get(at.checked_sub(1)?)?;
    EFFORTS.iter().position(|effort| effort == level)
}

/// « Switch model? », asked when the conversation goes on with another one.
fn asks_to_switch(text: &str) -> bool {
    let lines = lines(text);
    let tail = &lines[lines.len().saturating_sub(12)..];
    tail.iter().any(|line| line.trim() == "Switch model?")
        && tail.iter().any(|line| line.contains("esc to cancel"))
}

/// The same, with « Yes, switch to … » highlighted: what ↩ would choose.
fn confirms_switch(text: &str) -> bool {
    asks_to_switch(text)
        && lines(text)
            .iter()
            .any(|line| line.trim_start().starts_with("❯ 1. Yes, switch to"))
}

#[cfg(test)]
#[path = "live/tests.rs"]
mod tests;
