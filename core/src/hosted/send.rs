//! The user's message in Claude Code's input box, then Enter: each once the screen shows that the one
//! before was taken.
//!
//! - Enter goes only after the message shows in the box. A request that comes in between takes the
//!   keyboard, and Enter would answer it: **Mirador answers no request**. While the box holds a text,
//!   Claude Code gives its requests no key (`live`).
//! - After Enter, the box no longer holds the message. Otherwise it was not sent (a list under the
//!   box took the key, for instance): Mirador says so and keeps the user's draft.
//!
//! On a screen without the box as Claude Code 2.1.355 draws it (it still starts, another version),
//! nothing can be checked: the message goes in, then Enter a moment later.

use super::HostedError;
use super::input::{self, ENTER};
use super::live::{self, BACKSPACE, KEY, Terminal, wait};
use std::time::Duration;

/// Without a box to look at: Claude Code takes a long text in a moment, and an Enter that arrives
/// inside it would be taken as a line break.
const SETTLE: Duration = Duration::from_millis(120);
/// For a long message to show.
const SHOWN: Duration = Duration::from_secs(4);
/// The end of a message shown in part, to know it by: this many letters.
const END: usize = 24;
/// How the box shows a long paste: « [Pasted text #1 +11 lines] ».
const FOLDED: &str = "[Pasted text #";

/// Types `text` in the input box and sends it. `pasted`: the parts of it that the user pasted.
pub fn send(terminal: &impl Terminal, text: &str, pasted: &[String]) -> Result<(), HostedError> {
    let bytes = input::message_bytes(text, pasted, terminal.takes_paste())?;
    let before = live::draft(&terminal.text());
    terminal.write(&bytes)?;
    let Some(before) = before else {
        terminal.pause(SETTLE);
        return terminal.write(ENTER);
    };
    let message = Message::new(text, &before, !pasted.is_empty());
    let shown = wait(terminal, SHOWN, |screen| {
        message.is_in_box(screen).then_some(())
    });
    // There, drawn another way than expected: read as it is.
    let drawn = match shown {
        Some(()) => None,
        None => Some(
            live::draft(&terminal.text())
                .filter(|draft| !draft.is_empty() && *draft != before)
                .ok_or(HostedError::NotSent)?,
        ),
    };
    let is_still_there = |screen: &str| match &drawn {
        None => message.is_in_box(screen),
        Some(drawn) => live::draft(screen).as_ref() == Some(drawn),
    };
    // Twice at most: a list under the box took the first one. The box still holds the message, so
    // the second one can only send it.
    for _ in 0..2 {
        terminal.write(ENTER)?;
        let left = wait(terminal, KEY, |screen| {
            (!is_still_there(screen)).then_some(())
        });
        if left.is_some() {
            return Ok(());
        }
    }
    // Out of the box: sent again from Mirador, it would be there twice.
    terminal.write(&vec![BACKSPACE; text.chars().count() + 1])?;
    Err(HostedError::NotSent)
}

/// A message, as the input box shows it.
struct Message {
    /// It has letters or digits: they are enough to know it by.
    has_letters: bool,
    /// Alone in the box, or after what it held.
    whole: [String; 2],
    has_pasted: bool,
}

impl Message {
    fn new(text: &str, before: &str, has_pasted: bool) -> Self {
        let has_letters = text.chars().any(char::is_alphanumeric);
        let after_draft = format!("{before}{text}");
        Self {
            has_letters,
            whole: [text, &after_draft].map(|text| signs(text, has_letters)),
            has_pasted,
        }
    }

    fn is_in_box(&self, screen: &str) -> bool {
        let lines = live::lines(screen);
        let Some(below) = lines.iter().rposition(|line| live::is_rule(line)) else {
            return false;
        };
        let above = lines[..below].iter().rposition(|line| live::is_rule(line));
        let typed = lines[above.map_or(0, |above| above + 1)..below].join("\n");
        if self.has_pasted && typed.contains(FOLDED) {
            return true;
        }
        let typed = signs(&typed, self.has_letters);
        let is_long = typed.chars().count() >= END;
        self.whole.iter().any(|whole| match above {
            // A long message scrolls in the box (« ─── ↑ 46 more ─── »): its last lines.
            Some(_) => typed == *whole || (is_long && whole.ends_with(&typed)),
            // The box's upper rule is off the screen, with its first lines.
            None => {
                let from = whole.char_indices().rev().nth(END - 1);
                from.is_some_and(|(from, _)| typed.ends_with(&whole[from..]))
            }
        })
    }
}

/// Its letters and digits, or all its signs: the terminal cuts the lines, and may draw the rest
/// another way.
fn signs(text: &str, letters_only: bool) -> String {
    let counts = |c: &char| match letters_only {
        true => c.is_alphanumeric(),
        false => !c.is_whitespace() && *c != '❯',
    };
    text.chars().filter(counts).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A stand-in for Claude Code's screen: its input box, a request over it, a list under it.
    #[derive(Default)]
    struct Screen {
        draft: RefCell<String>,
        sent: RefCell<Vec<String>>,
        /// Enters a list under the box takes.
        taken: Cell<usize>,
        /// A request comes with the message: it has the keyboard.
        request: bool,
        answered: Cell<bool>,
        /// Shown in the empty box.
        hint: &'static str,
        /// The box shows the last lines of the message: with « ↑ 46 more » in its upper rule, or
        /// without that rule.
        tall: Option<bool>,
        /// Another version's screen.
        unknown: bool,
        written: Cell<bool>,
    }

    impl Terminal for Screen {
        fn text(&self) -> String {
            let rule = "─".repeat(60);
            if self.unknown {
                return "Autre écran".into();
            }
            if self.request && self.written.get() {
                return format!(
                    "{rule}\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n Esc to cancel"
                );
            }
            let draft = self.draft.borrow();
            let shown = if draft.is_empty() { self.hint } else { &draft };
            let shown = shown.replace('\n', "\n  ");
            if let Some(told) = self.tall.filter(|_| !draft.is_empty()) {
                let from = shown.lines().count().saturating_sub(3);
                let last: Vec<&str> = shown.lines().skip(from).collect();
                let above = if told {
                    format!("─── ↑ {from} more {rule}\n")
                } else {
                    String::new()
                };
                return format!("{above}{}\n{rule}\n  ⏸ manual mode on", last.join("\n"));
            }
            format!("Bonjour\n{rule}\n❯ {shown}\n{rule}\n  ⏸ manual mode on")
        }

        fn takes_paste(&self) -> bool {
            true
        }

        fn write(&self, bytes: &[u8]) -> Result<(), HostedError> {
            let text = String::from_utf8(bytes.to_vec()).unwrap();
            self.written.set(true);
            if self.request {
                self.answered.set(self.answered.get() || text == "\r");
                return Ok(());
            }
            let mut draft = self.draft.borrow_mut();
            if text == "\r" {
                if self.taken.get() > 0 {
                    self.taken.set(self.taken.get() - 1);
                } else {
                    self.sent.borrow_mut().push(draft.clone());
                    draft.clear();
                }
                return Ok(());
            }
            for go in text.split_inclusive("\x1b[201~") {
                let go = go.replace("\x1b[200~", "").replace("\x1b[201~", "");
                for c in go.chars() {
                    match c {
                        '\x7f' => drop(draft.pop()),
                        '\r' => draft.push('\n'),
                        c => draft.push(c),
                    }
                }
            }
            Ok(())
        }

        fn pause(&self, _: Duration) {}
    }

    const TEXT: &str = "Regarde l’été :\n\n- un\n- deux @src/a.ts";

    #[test]
    fn a_message_is_sent_once() {
        let screen = Screen::default();
        send(&screen, TEXT, &[]).unwrap();
        assert_eq!(*screen.sent.borrow(), [format!("{TEXT} ")]);
        // Signs only, and the words of the empty box.
        let screen = Screen {
            hint: "Press up to edit queued messages",
            ..Screen::default()
        };
        for text in ["?", "messages", "🙂"] {
            send(&screen, text, &[]).unwrap();
        }
        assert_eq!(*screen.sent.borrow(), ["?", "messages", "🙂"]);
    }

    #[test]
    fn a_message_shown_in_part_is_sent() {
        let text: Vec<String> = (0..80).map(|n| format!("ligne {n} mot mot")).collect();
        let text = text.join("\n");
        for told in [true, false] {
            let screen = Screen {
                tall: Some(told),
                ..Screen::default()
            };
            send(&screen, &text, &[]).unwrap();
            assert_eq!(*screen.sent.borrow(), [text.as_str()]);
        }
    }

    #[test]
    fn a_request_that_comes_first_gets_no_enter() {
        let screen = Screen {
            request: true,
            ..Screen::default()
        };
        assert_eq!(send(&screen, TEXT, &[]), Err(HostedError::NotSent));
        assert!(!screen.answered.get());
    }

    #[test]
    fn an_enter_that_does_nothing_is_said() {
        // A list took the first one.
        let screen = Screen::default();
        screen.taken.set(1);
        send(&screen, TEXT, &[]).unwrap();
        assert_eq!(screen.sent.borrow().len(), 1);
        // All of them: not sent, and out of the box.
        let screen = Screen::default();
        screen.taken.set(9);
        assert_eq!(send(&screen, TEXT, &[]), Err(HostedError::NotSent));
        assert!(screen.sent.borrow().is_empty());
        assert_eq!(*screen.draft.borrow(), "");
    }

    #[test]
    fn a_screen_read_no_more_still_takes_messages() {
        let screen = Screen {
            unknown: true,
            ..Screen::default()
        };
        send(&screen, "Va", &[]).unwrap();
        assert_eq!(*screen.sent.borrow(), ["Va"]);
    }
}
