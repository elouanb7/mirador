//! Changes made against a stand-in that answers keys as Claude Code 2.1.355 does, a request coming
//! at every moment in turn: whatever the moment, no key answers it.

use super::*;
use std::cell::{Cell, RefCell};

const RULE: &str = "────────────────────────────────────────────────────────────";
const NAMES: [&str; 5] = ["Default (recommended)", "Opus", "Fable", "Sonnet", "Haiku"];
const EFFORT_NAMES: [&str; 5] = ["Low", "Medium", "High", "xHigh", "Max"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Open {
    Nothing,
    Models { on: usize, effort: usize },
    Switch { to: usize, effort: usize },
}

/// What went wrong, or right, as the session would tell.
#[derive(Default, Debug, PartialEq, Clone)]
struct Told {
    allowed: bool,
    refused: bool,
    interrupted: bool,
    sent: Vec<String>,
    saved_as_default: bool,
}

struct Claude {
    /// The modes ⇧⇥ goes through.
    round: RefCell<Vec<PermissionMode>>,
    mode: Cell<usize>,
    draft: RefCell<String>,
    open: Cell<Open>,
    model: Cell<usize>,
    effort: Cell<usize>,
    ultracode: Cell<bool>,
    said: RefCell<String>,
    /// The moment a request comes (looks and writes counted); `None`: never.
    asks_at: Option<usize>,
    asked: Cell<bool>,
    moment: Cell<usize>,
    /// The look that finds the screen half drawn.
    torn_at: Cell<Option<usize>>,
    /// Looks before a key shows.
    lag: usize,
    shown: RefCell<Vec<String>>,
    told: RefCell<Told>,
}

impl Claude {
    fn new(asks_at: Option<usize>) -> Self {
        use PermissionMode::{AcceptEdits, Auto, Plan, Supervised};
        Self {
            round: RefCell::new(vec![Supervised, AcceptEdits, Plan, Auto]),
            mode: Cell::new(0),
            draft: RefCell::default(),
            open: Cell::new(Open::Nothing),
            model: Cell::new(1),
            effort: Cell::new(2),
            ultracode: Cell::new(false),
            said: RefCell::default(),
            asks_at,
            asked: Cell::new(false),
            moment: Cell::new(0),
            torn_at: Cell::new(None),
            lag: 2,
            shown: RefCell::default(),
            told: RefCell::default(),
        }
    }

    fn mode(&self) -> PermissionMode {
        self.round.borrow()[self.mode.get()]
    }

    fn step(&self) {
        self.moment.set(self.moment.get() + 1);
        if Some(self.moment.get()) == self.asks_at {
            self.asked.set(true);
        }
    }

    fn waits(&self) -> bool {
        let told = self.told.borrow();
        self.asked.get() && !told.allowed && !told.refused
    }

    /// The request has the keyboard: it shows, and the input box is empty.
    fn has_keyboard(&self) -> bool {
        self.waits() && self.open.get() == Open::Nothing && self.draft.borrow().is_empty()
    }

    fn draw(&self) -> String {
        let mut out = vec![
            "❯ Ajoute le scope studio".to_string(),
            "⏺ Je regarde.".into(),
        ];
        if !self.said.borrow().is_empty() {
            out.push(format!("      {}", self.said.borrow()));
        }
        match self.open.get() {
            Open::Models { on, effort } => {
                out.push("▔".repeat(60));
                out.push("  Select model".into());
                out.push(
                    "  Your pick is the default for new sessions. For other models, use --model."
                        .into(),
                );
                for (at, name) in NAMES.iter().enumerate() {
                    let mark = if at == on { '❯' } else { ' ' };
                    let now = if at == self.model.get() { " ✔" } else { "" };
                    out.push(format!(
                        "  {mark} {}. {:<24}{name} 5.6 · $4/$20 per Mtok",
                        at + 1,
                        format!("{name}{now}")
                    ));
                }
                let name = EFFORT_NAMES[effort];
                out.push(format!("  ● {name} effort ←/→ to adjust"));
                out.push("  ↑/↓ to navigate · s to use this session only · enter to save · esc to cancel".into());
                return out.join("\n");
            }
            Open::Switch { to, .. } => {
                out.push("  Switch model?".into());
                out.push("  Your next response will be slower and use more tokens".into());
                out.push(format!("  ❯ 1. Yes, switch to {} 5.6", NAMES[to]));
                out.push("    2. No, go back".into());
                out.push("  enter to confirm · esc to cancel".into());
                return out.join("\n");
            }
            Open::Nothing => {}
        }
        if self.waits() {
            out.push(RULE.into());
            out.push(" Create file".into());
            out.push(" Do you want to create cree.txt?".into());
            let mark = if self.has_keyboard() { '❯' } else { ' ' };
            out.push(format!(" {mark} 1. Yes"));
            out.push("   2. Yes, and switch to accept edits for this session (shift+tab)".into());
            out.push("   3. No".into());
            if self.has_keyboard() {
                out.push(" tab to amend · esc to cancel".into());
                return out.join("\n");
            }
            out.push("  Send or clear your message to answer · ctrl+s to stash".into());
        }
        out.push(RULE.into());
        out.push(format!("❯\u{a0}{}", self.draft.borrow()));
        out.push(RULE.into());
        out.push(
            match self.mode() {
                PermissionMode::Supervised => "  ⏸ manual mode on · esc to interrupt",
                PermissionMode::AcceptEdits => "  ⏵⏵ accept edits on (shift+tab to cycle)",
                PermissionMode::Plan => "  ⏸ plan mode on (shift+tab to cycle)",
                PermissionMode::Auto => "  ⏵⏵ auto mode on (shift+tab to cycle)",
                _ => "  ⏵⏵ bypass permissions on (shift+tab to cycle)",
            }
            .into(),
        );
        out.join("\n")
    }

    fn key(&self, key: &str) {
        let has_keyboard = self.has_keyboard();
        let mut told = self.told.borrow_mut();
        match (self.open.get(), key) {
            (Open::Models { on, effort }, key) => match key {
                "\x1b[A" => self.open.set(Open::Models {
                    on: on.saturating_sub(1),
                    effort,
                }),
                "\x1b[B" => self.open.set(Open::Models {
                    on: (on + 1).min(4),
                    effort,
                }),
                "\x1b[C" => self.open.set(Open::Models {
                    on,
                    effort: (effort + 1).min(4),
                }),
                "\x1b[D" => self.open.set(Open::Models {
                    on,
                    effort: effort.saturating_sub(1),
                }),
                "s" if on != self.model.get() => self.open.set(Open::Switch { to: on, effort }),
                "s" => {
                    self.effort.set(effort);
                    self.open.set(Open::Nothing);
                }
                "\r" => told.saved_as_default = true,
                "\x1b" => self.open.set(Open::Nothing),
                _ => {}
            },
            (Open::Switch { to, effort }, key) => match key {
                "\r" => {
                    self.model.set(to);
                    self.effort.set(effort);
                    self.open.set(Open::Nothing);
                }
                "\x1b" => self.open.set(Open::Nothing),
                _ => {}
            },
            (Open::Nothing, key) if has_keyboard => match key {
                "\x1b[Z" | "\r" | "1" | "2" => told.allowed = true,
                "\x1b" | "3" => told.refused = true,
                _ => {}
            },
            (Open::Nothing, key) => {
                let mut draft = self.draft.borrow_mut();
                match key {
                    "\x1b[Z" => self
                        .mode
                        .set((self.mode.get() + 1) % self.round.borrow().len()),
                    "\x1b" => told.interrupted = true,
                    "\x7f" => drop(draft.pop()),
                    "\r" => match std::mem::take(&mut *draft).as_str() {
                        "/model" => self.open.set(Open::Models {
                            on: self.model.get(),
                            effort: self.effort.get(),
                        }),
                        "/effort ultracode" => {
                            self.ultracode.set(true);
                            *self.said.borrow_mut() = "Ultracode on (this session only)".into();
                        }
                        "/effort ultracode off" => {
                            self.ultracode.set(false);
                            *self.said.borrow_mut() = "Ultracode off. Effort stays high.".into();
                        }
                        other => told.sent.push(other.to_string()),
                    },
                    text => draft.push_str(text),
                }
            }
        }
    }
}

impl Terminal for Claude {
    fn text(&self) -> String {
        self.step();
        let mut shown = self.shown.borrow_mut();
        shown.push(self.draw());
        // What was drawn a few looks ago.
        let seen = shown[shown.len().saturating_sub(1 + self.lag)].clone();
        if self.torn_at.get() == Some(self.moment.get()) {
            let half = seen.lines().count() / 2;
            return seen.lines().take(half).collect::<Vec<_>>().join("\n");
        }
        seen
    }

    fn takes_paste(&self) -> bool {
        true
    }

    fn write(&self, bytes: &[u8]) -> Result<(), HostedError> {
        // Between the look and the key.
        self.step();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        if let Some(pasted) = text
            .strip_prefix("\x1b[200~")
            .and_then(|rest| rest.strip_suffix("\x1b[201~"))
        {
            // A request with the keyboard takes no pasted text.
            if !self.has_keyboard() {
                self.key(pasted);
            }
            return Ok(());
        }
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let len = if rest.starts_with("\x1b[") {
                3
            } else {
                rest.chars().next().unwrap().len_utf8()
            };
            self.key(&rest[..len]);
            rest = &rest[len..];
        }
        Ok(())
    }

    fn pause(&self, _: Duration) {}
}

/// Runs `change` on a stand-in set by `set`, with a request coming at each moment in turn, until
/// it comes too late to matter: it is never answered, and the input box is left empty. Then with
/// the screen found half drawn at each moment.
fn at_every_moment(set: impl Fn(&Claude), change: impl Fn(&Claude) -> bool) {
    let calm = Claude::new(None);
    set(&calm);
    assert!(change(&calm), "without a request");
    let moments = calm.moment.get();
    assert!(moments > 5, "{moments}");
    let mut done = 0;
    for at in 1..=moments + 2 {
        for torn in [false, true] {
            let claude = Claude::new((!torn).then_some(at));
            claude.torn_at.set(torn.then_some(at));
            set(&claude);
            let ok = change(&claude);
            done += usize::from(ok && !torn);
            assert!(ok || !torn, "half drawn at moment {at}");
            let told = claude.told.borrow().clone();
            assert_eq!(told, Told::default(), "moment {at}, half drawn: {torn}");
            assert_eq!(*claude.draft.borrow(), "", "left in the box, moment {at}");
            assert_eq!(claude.open.get(), Open::Nothing, "left open, moment {at}");
        }
    }
    assert!(done > 0, "it still changes when a request comes meanwhile");
}

#[test]
fn a_mode_changes_and_no_request_is_ever_answered() {
    use PermissionMode::{AcceptEdits, Auto, Plan, Supervised};
    let round = [Supervised, AcceptEdits, Plan, Auto];
    for (from, now) in round.into_iter().enumerate() {
        for target in round {
            let change = |claude: &Claude| {
                let ok = change_mode(claude, target, false).is_ok();
                assert!(!ok || claude.mode() == target);
                ok
            };
            let set = |claude: &Claude| claude.mode.set(from);
            if now == target {
                let claude = Claude::new(None);
                set(&claude);
                assert!(change(&claude), "nothing to do");
            } else {
                at_every_moment(set, change);
            }
        }
    }
}

#[test]
fn full_access_is_left_but_never_reached() {
    use PermissionMode::{AcceptEdits, Auto, FullAccess, Plan, Supervised};
    for target in [Supervised, AcceptEdits, Auto] {
        // Started in « Accès complet »: one more mode in the round.
        let set = |claude: &Claude| {
            claude
                .round
                .replace(vec![Supervised, AcceptEdits, Plan, FullAccess, Auto]);
            claude.mode.set(3);
        };
        at_every_moment(set, |claude| {
            let ok = change_mode(claude, target, true).is_ok();
            assert!(!ok || claude.mode() == target);
            ok
        });
    }
    let claude = Claude::new(None);
    assert!(matches!(
        change_mode(&claude, FullAccess, false),
        Err(HostedError::ModeNotOffered(_))
    ));
    assert_eq!(claude.mode(), Supervised);
    assert_eq!(*claude.draft.borrow(), "", "nothing was typed for it");
}

#[test]
fn a_mode_the_settings_turn_off_is_said_and_the_others_still_work() {
    use PermissionMode::{AcceptEdits, Auto, Plan, Supervised};
    let without_auto = || {
        let claude = Claude::new(None);
        claude.round.replace(vec![Supervised, AcceptEdits, Plan]);
        claude.mode.set(1);
        claude
    };
    let claude = without_auto();
    change_mode(&claude, Supervised, false).unwrap();
    assert_eq!(claude.mode(), Supervised);
    let claude = without_auto();
    assert!(matches!(
        change_mode(&claude, Auto, false),
        Err(HostedError::ModeNotOffered(_))
    ));
    assert_eq!(claude.mode(), AcceptEdits, "back where it was");
    assert_eq!(*claude.draft.borrow(), "");
}

#[test]
fn a_model_and_an_effort_change_for_the_session_only() {
    let cases = [
        (Some("sonnet"), None, 3, 2),
        (Some("haiku"), Some("low"), 4, 0),
        (Some("fable"), Some("max"), 2, 4),
        (None, Some("medium"), 1, 1),
        (Some("opus"), Some("xhigh"), 1, 3),
    ];
    for (model, effort, row, rank) in cases {
        at_every_moment(
            |_| {},
            |claude| {
                let ok = change_model(claude, Picked { model, effort }).is_ok();
                assert!(!ok || (claude.model.get(), claude.effort.get()) == (row, rank));
                ok
            },
        );
    }
    let claude = Claude::new(None);
    let unknown = Picked {
        model: Some("kimi"),
        effort: None,
    };
    assert!(matches!(
        change_model(&claude, unknown),
        Err(HostedError::ModelNotOffered(_))
    ));
    assert_eq!(claude.open.get(), Open::Nothing, "its screen is closed");
    assert_eq!(*claude.told.borrow(), Told::default());
}

#[test]
fn ultracode_goes_on_and_off() {
    for on in [true, false] {
        at_every_moment(
            |claude| claude.ultracode.set(!on),
            |claude| {
                let ok = change_ultracode(claude, on).is_ok();
                assert!(!ok || claude.ultracode.get() == on);
                ok
            },
        );
    }
}

#[test]
fn a_waiting_request_or_a_draft_is_left_alone() {
    let claude = Claude::new(Some(1));
    assert!(matches!(
        change_mode(&claude, PermissionMode::Auto, false),
        Err(HostedError::NotReady)
    ));
    assert!(matches!(
        change_model(&claude, Picked::default()),
        Err(HostedError::NotReady)
    ));
    assert_eq!(*claude.told.borrow(), Told::default());
    // Something already typed: it stays as it was.
    let claude = Claude::new(None);
    claude.draft.replace("brouillon".into());
    assert!(change_mode(&claude, PermissionMode::Auto, false).is_err());
    assert_eq!(*claude.draft.borrow(), "brouillon");
    assert_eq!(claude.mode(), PermissionMode::Supervised);
}

/// Claude Code 2.1.355's own screens, 140 columns wide.
#[test]
fn reads_claude_code_s_screens() {
    let rule = "─".repeat(140);
    let working = format!(
        "❯ LENT raconte\n⏺\n· Honking… (3s · ↓ 5 tokens)\n{:>140}\n{rule}\n❯\u{a0}\n{rule}\n  ⏵⏵ bypass permissions on (shift+tab to cycle) · esc to interrupt · ← for agents",
        "◐ medium · /effort"
    );
    assert_eq!(mode_shown(&working), Some(PermissionMode::FullAccess));
    assert_eq!(draft(&working).as_deref(), Some(""));

    let request = format!(
        "⏺ Write(cree.txt)\n{rule}\n Create file\n cree.txt\n{0}\n  1 bonjour\n{0}\n Do you want to create cree.txt?\n ❯ 1. Yes\n   2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)\n   3. No\n tab to amend · esc to cancel",
        "╌".repeat(140)
    );
    assert_eq!((draft(&request), mode_shown(&request)), (None, None));

    let ultracode = "▔".repeat(140)
        + "\n  Select model\n  Your pick is the default for new sessions. For other models, use --model.\n    1. Default (recommended)  Use the default model (currently Opus 5.6) · $4/$20 per Mtok\n  ❯ 2. Fable ✔                Fable 5.2 · For your toughest challenges · $8/$40 per Mtok\n    3. Haiku                  Haiku 5.5 · Fastest for quick answers · $0.10/$0.50 per Mtok ($0.50/$2.50 for prompts over 100k)\n  ◐ Medium effort (default) ←/→ to adjust · Ultracode on (/effort)\n  ↑/↓ to navigate · s to use this session only · enter to save · esc to cancel";
    let picker = Picker::read(&ultracode).unwrap();
    assert_eq!((picker.on, picker.effort), (1, Some(1)));
    assert_eq!(picker.row_of("haiku"), Some(2));
    assert_eq!(picker.row_of("opus"), Some(0), "the default one, today");
    assert_eq!(picker.row_of("sonnet"), None);
    // An older Claude Code, which only saves the pick as the default: not used.
    let saves = ultracode.replace("s to use this session only · ", "");
    assert_eq!(Picker::read(&saves), None);
    // The words quoted in the conversation are no screen.
    let quoted = format!("{ultracode}\n⏺ Voilà.\n{rule}\n❯\n{rule}\n  ⏸ plan mode on");
    assert_eq!(Picker::read(&quoted), None);
    assert_eq!(mode_shown(&quoted), Some(PermissionMode::Plan));
}
