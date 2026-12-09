//! What a hosted session's terminal shows, read as a terminal would draw it (`vt100`), and the
//! blocking screens of Claude Code that no hook reports: the folder-trust prompt, the first-run
//! theme, the login, an MCP server to approve, a permission asked in the terminal…
//!
//! Detection reads the bottom of the screen in plain words (frames and the selection mark left
//! out). It is a heuristic on Claude Code's English texts (read in its 2.1.336 binary): a newer
//! version may word them otherwise, and then no dialog shows (the session waits; « Arrêter »
//! still works).

use serde::{Deserialize, Serialize};
use std::num::NonZeroU16;
use std::sync::atomic::{AtomicU64, Ordering};

/// The terminal's size: wide enough that Claude Code's dialogs seldom wrap.
pub const ROWS: u16 = 40;
pub const COLS: u16 = 140;
/// Lines kept above the screen: the ring buffer of what scrolled away.
const SCROLLBACK: usize = 200;
/// Dialogs are looked for in the screen's last lines that hold something.
const DIALOG_LINES: usize = 30;
/// « Press Enter to continue » counts only at the very bottom.
const CONTINUE_LINES: usize = 6;
/// A dialog that goes and comes back within this time (ms) is the same one: Claude Code's
/// renderer erases and redraws, and a redraw split across two reads hides it for a moment.
pub const REDRAW_GRACE_MS: i64 = 1500;
/// Lines of a permission prompt kept for its card: the tool, the command, its description.
const PROMPT_LINES: usize = 8;

/// The numbers given to the dialogs, unique in this run.
static NEXT_DIALOG: AtomicU64 = AtomicU64::new(1);

/// A key the user's click sends to the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Chooses the option the dialog highlights (Claude Code's default).
    Enter,
    /// Cancels, or answers « No » where the dialog says `(esc)`.
    Escape,
}

impl Key {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Key::Enter => super::input::ENTER,
            Key::Escape => super::input::ESCAPE,
        }
    }
}

/// A button under a dialog: its words (in French, translated where shown) and the key it sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogAction {
    pub label: &'static str,
    pub key: Key,
}

/// The screens Claude Code blocks on, outside the hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogKind {
    /// « Quick safety check: Is this a project you created or one you trust? » (a folder Claude
    /// Code has not run in yet).
    FolderTrust,
    /// The first run's « Choose the text style that looks best with your terminal ».
    Theme,
    /// « Select login method »: no account yet.
    Login,
    /// « Do you want to use this API key? » (`ANTHROPIC_API_KEY` in the environment).
    ApiKey,
    /// The warning of the bypass permissions mode.
    BypassPermissions,
    /// Several MCP servers of `.mcp.json` to approve.
    McpServers,
    /// One MCP server of `.mcp.json` to approve.
    McpServer,
    /// A permission asked in the terminal (the hook was absent, or its wait ran out).
    Permission,
    /// « Press Enter to continue » (a usage limit that reset, for instance).
    Continue,
}

impl DialogKind {
    /// What the chat shows as the dialog's title.
    pub fn title(self) -> &'static str {
        match self {
            Self::FolderTrust => tr!("Claude Code demande s’il peut faire confiance à ce dossier"),
            Self::Theme => tr!("Claude Code demande un thème d’affichage"),
            Self::Login => tr!("Claude Code demande une connexion"),
            Self::ApiKey => tr!("Claude Code demande quelle clé API utiliser"),
            Self::BypassPermissions => {
                tr!("Claude Code demande d’accepter le mode sans autorisations")
            }
            Self::McpServers => tr!("Le projet déclare plusieurs serveurs MCP"),
            Self::McpServer => tr!("Le projet déclare un serveur MCP"),
            Self::Permission => tr!("Claude Code demande une autorisation dans son terminal"),
            Self::Continue => tr!("Claude Code attend Entrée pour continuer"),
        }
    }

    /// One or two sentences under the title.
    pub fn detail(self) -> &'static str {
        match self {
            Self::FolderTrust => {
                tr!(
                    "Première session de Claude Code dans ce dossier : il demande si son contenu est sûr avant d’en lire les réglages. « Faire confiance au dossier » répond oui, comme dans un terminal ; sinon, arrêter la session."
                )
            }
            Self::Theme => {
                tr!(
                    "Premier lancement de Claude Code. Le thème ne compte pas ici : le terminal de la session n’est pas affiché."
                )
            }
            Self::Login => {
                tr!(
                    "La connexion se fait une fois dans un terminal, avec la commande claude ; la session se relance ensuite depuis Mirador."
                )
            }
            Self::ApiKey => {
                tr!(
                    "Une clé ANTHROPIC_API_KEY est définie dans l’environnement. Le choix se fait une fois dans un terminal, avec la commande claude dans ce dossier."
                )
            }
            Self::BypassPermissions => {
                tr!(
                    "Mirador n’accepte pas ce mode à la place de l’utilisateur : le choix se fait dans un terminal, ou en retirant ce mode des réglages de Claude Code."
                )
            }
            Self::McpServers => {
                tr!(
                    "Le choix des serveurs du fichier .mcp.json se fait une fois dans un terminal, avec la commande claude dans ce dossier."
                )
            }
            Self::McpServer => {
                tr!(
                    "Claude Code demande s’il peut utiliser le serveur du fichier .mcp.json de ce projet. « Utiliser le serveur » l’accepte pour ce projet ; sinon, arrêter la session."
                )
            }
            Self::Permission => {
                tr!(
                    "La demande n’est pas passée par Mirador (hooks absents, ou attente dépassée). « Autoriser » accepte cette fois seulement ; « Refuser » répond non."
                )
            }
            Self::Continue => {
                tr!(
                    "Un message de Claude Code demande d’appuyer sur Entrée, après la reprise d’une limite d’usage par exemple."
                )
            }
        }
    }

    /// The buttons that answer it, the first one the main one. None: the user answers it
    /// elsewhere (a terminal), or stops the session.
    pub fn actions(self) -> &'static [DialogAction] {
        const TRUST: &[DialogAction] = &[DialogAction {
            label: tr_key!("Faire confiance au dossier"),
            key: Key::Enter,
        }];
        const THEME: &[DialogAction] = &[DialogAction {
            label: tr_key!("Garder le thème proposé"),
            key: Key::Enter,
        }];
        const MCP: &[DialogAction] = &[DialogAction {
            label: tr_key!("Utiliser le serveur"),
            key: Key::Enter,
        }];
        const PERMISSION: &[DialogAction] = &[
            DialogAction {
                label: tr_key!("Autoriser"),
                key: Key::Enter,
            },
            DialogAction {
                label: tr_key!("Refuser"),
                key: Key::Escape,
            },
        ];
        const CONTINUE: &[DialogAction] = &[DialogAction {
            label: tr_key!("Continuer"),
            key: Key::Enter,
        }];
        match self {
            Self::FolderTrust => TRUST,
            Self::Theme => THEME,
            Self::McpServer => MCP,
            Self::Permission => PERMISSION,
            Self::Continue => CONTINUE,
            Self::Login | Self::ApiKey | Self::BypassPermissions | Self::McpServers => &[],
        }
    }
}

/// A dialog on the screen, as one occurrence: its kind, its number and when it appeared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownDialog {
    pub kind: DialogKind,
    /// Unique in this run. The same while the dialog stays, a redraw that hid it for a moment
    /// included; a new one once a key answered it and Claude Code drew a dialog again.
    pub id: u64,
    /// When it appeared (ms).
    pub since: i64,
}

/// The dialog the screen shows, if any. `screen`: the screen's text, one line per row.
pub fn detect_dialog(screen: &str) -> Option<DialogKind> {
    let lines: Vec<&str> = screen.lines().filter(|l| !l.trim().is_empty()).collect();
    let bottom = |count: usize| plain(&lines[lines.len().saturating_sub(count)..].join(" "));
    let text = bottom(DIALOG_LINES);
    let has = |words: &str| text.contains(words);
    if (has("quick safety check") && has("trust"))
        || has("do you trust the files in this folder")
        || (has("accessing workspace") && has("trust this folder"))
    {
        return Some(DialogKind::FolderTrust);
    }
    if has("choose the text style that looks best with your terminal") {
        return Some(DialogKind::Theme);
    }
    if has("select login method")
        || (has("claude account with subscription") && has("anthropic console account"))
    {
        return Some(DialogKind::Login);
    }
    if has("do you want to use this api key") {
        return Some(DialogKind::ApiKey);
    }
    if has("bypass permissions mode") && (has("yes, i accept") || has("no, exit")) {
        return Some(DialogKind::BypassPermissions);
    }
    if has("new mcp servers found in this project") {
        return Some(DialogKind::McpServers);
    }
    if has("new mcp server found in this project") {
        return Some(DialogKind::McpServer);
    }
    let asks = [
        "do you want to proceed?",
        "do you want to make this edit",
        "do you want to create",
        "do you want to allow",
    ];
    if asks.iter().any(|words| has(words)) && has("1. yes") {
        return Some(DialogKind::Permission);
    }
    if bottom(CONTINUE_LINES).contains("press enter to continue") {
        return Some(DialogKind::Continue);
    }
    None
}

/// Lowercase words, one space apart: frames, rules and the selection mark are left out, so a
/// sentence wrapped in a box reads in one piece.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = true;
    for c in text.chars() {
        let blank = c.is_whitespace()
            || ('\u{2500}'..='\u{259f}').contains(&c)
            || matches!(c, '❯' | '›' | '▶' | '●' | '◯' | '✔');
        if blank {
            if !space {
                out.push(' ');
                space = true;
            }
        } else {
            out.extend(c.to_lowercase());
            space = false;
        }
    }
    out.trim_end().to_string()
}

/// The lines of a permission prompt above its question (« Do you want to proceed? »): the tool,
/// the command or the file, its description, as the terminal draws them, frames left out. The
/// command shows as is on the card: it is what « Autoriser » accepts. Empty when the screen
/// shows no such question.
pub fn prompt_lines(screen: &str) -> Vec<String> {
    let lines: Vec<&str> = screen.lines().filter(|l| !l.trim().is_empty()).collect();
    let window = &lines[lines.len().saturating_sub(DIALOG_LINES)..];
    let Some(question) = window
        .iter()
        .rposition(|line| plain(line).starts_with("do you want to"))
    else {
        return Vec::new();
    };
    // Up to the frame or the rule that opens the prompt.
    let start = window[..question]
        .iter()
        .rposition(|line| is_rule(line))
        .map_or(0, |rule| rule + 1);
    let kept: Vec<String> = window[start..question]
        .iter()
        .map(|line| unframed(line))
        .filter(|line| !line.trim().is_empty())
        .collect();
    kept[kept.len().saturating_sub(PROMPT_LINES)..].to_vec()
}

/// A line drawn with box characters only: a frame's top or a rule.
fn is_rule(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty() && line.chars().all(|c| ('\u{2500}'..='\u{257f}').contains(&c))
}

/// A line without the frame's sides and the trailing spaces; its own indent kept, less the
/// frame's margin.
fn unframed(line: &str) -> String {
    let line = line.trim_end();
    let line = line.strip_suffix('│').unwrap_or(line).trim_end();
    let trimmed = line.trim_start();
    match trimmed.strip_prefix('│') {
        Some(inner) => inner.strip_prefix(' ').unwrap_or(inner).to_string(),
        None => line.strip_prefix(' ').unwrap_or(line).to_string(),
    }
}

/// The terminal of one hosted session: every byte Claude Code writes goes through it.
pub struct Screen {
    parser: vt100::Parser,
    dialog: Option<ShownDialog>,
    /// The dialog that just went, and when: it keeps its number if it comes back at once.
    gone: Option<(ShownDialog, i64)>,
    /// A key answered the dialog shown: it waits no more, and the next one is a new one.
    answered: bool,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen {
    pub fn new() -> Self {
        let rows = NonZeroU16::new(ROWS).expect("rows");
        let cols = NonZeroU16::new(COLS).expect("cols");
        Self {
            parser: vt100::Parser::new(rows, cols, SCROLLBACK),
            dialog: None,
            gone: None,
            answered: false,
        }
    }

    /// Takes what the program wrote. True when the dialog shown changed.
    pub fn feed(&mut self, bytes: &[u8]) -> bool {
        self.feed_at(bytes, crate::util::now_ms())
    }

    /// [`Screen::feed`] at `now` (ms).
    pub fn feed_at(&mut self, bytes: &[u8], now: i64) -> bool {
        self.parser.process(bytes);
        let kind = detect_dialog(&self.text());
        let before = self.dialog;
        let after = match (before, kind) {
            (_, None) => None,
            (Some(shown), Some(kind)) if shown.kind == kind && !self.answered => Some(shown),
            (_, Some(kind)) => Some(self.appear(kind, now)),
        };
        if let Some(went) = before.filter(|b| after.map(|a| a.id) != Some(b.id)) {
            // An answered dialog that comes back is a new one: its key was spent.
            self.gone = (!self.answered).then_some((went, now));
            self.answered = false;
        }
        self.dialog = after;
        before != after
    }

    /// A dialog of `kind` appears: the one that just went if it is the same, else a new one.
    fn appear(&mut self, kind: DialogKind, now: i64) -> ShownDialog {
        if let Some((went, at)) = self.gone.take() {
            if went.kind == kind && now - at <= REDRAW_GRACE_MS {
                return went;
            }
        }
        ShownDialog {
            kind,
            id: NEXT_DIALOG.fetch_add(1, Ordering::Relaxed),
            since: now,
        }
    }

    /// The screen's text, one line per row.
    pub fn text(&self) -> String {
        self.parser.screen().contents()
    }

    /// The last `count` lines that hold something, without their trailing spaces.
    pub fn tail(&self, count: usize) -> Vec<String> {
        let lines: Vec<String> = self
            .text()
            .lines()
            .map(|l| l.trim_end().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        lines[lines.len().saturating_sub(count)..].to_vec()
    }

    /// The program asked for bracketed paste (`ESC [ ? 2004 h`): a pasted text arrives whole,
    /// its line breaks included, instead of being typed key by key.
    pub fn bracketed_paste(&self) -> bool {
        self.parser.screen().bracketed_paste()
    }

    /// The dialog waiting for the user: none once a key answered it (until Claude Code draws
    /// the next screen).
    pub fn dialog(&self) -> Option<ShownDialog> {
        self.dialog.filter(|_| !self.answered)
    }

    /// The dialog the screen shows, answered or not: a message typed now would go into it.
    pub fn shown(&self) -> Option<ShownDialog> {
        self.dialog
    }

    /// A key answered the dialog shown (the user's click, or the hook's decision for the same
    /// permission): it is no longer listed, and what Claude Code draws next is a new dialog.
    pub fn mark_answered(&mut self) {
        if self.dialog.is_some() {
            self.answered = true;
        }
    }

    /// The key went nowhere (the write failed): the dialog waits again.
    pub fn unmark_answered(&mut self, id: u64) {
        if self.dialog.is_some_and(|d| d.id == id) {
            self.answered = false;
        }
    }

    /// The lines of the permission prompt shown ([`prompt_lines`]); empty for other screens.
    pub fn prompt_lines(&self) -> Vec<String> {
        match self.dialog {
            Some(shown) if shown.kind == DialogKind::Permission => prompt_lines(&self.text()),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Claude Code 2.1.336's folder-trust prompt, as the terminal draws it.
    const TRUST: &str = "\
╭──────────────────────────────────────────────────────────────────────────────╮
│ Accessing workspace:                                                         │
│                                                                              │
│ /Users/someone/Code/portail                                                  │
│                                                                              │
│ Quick safety check: Is this a project you created or one you trust? (Like    │
│ your own code, a well-known open source project, or work from your team).    │
│                                                                              │
│ ❯ 1. Yes, I trust this folder                                                │
│   2. No, exit                                                                │
│                                                                              │
│ Enter to confirm · Esc to cancel                                             │
╰──────────────────────────────────────────────────────────────────────────────╯
";

    #[test]
    fn finds_the_folder_trust_prompt() {
        assert_eq!(detect_dialog(TRUST), Some(DialogKind::FolderTrust));
        let older = "Do you trust the files in this folder?\n\n❯ 1. Yes, proceed\n  2. No, exit";
        assert_eq!(detect_dialog(older), Some(DialogKind::FolderTrust));
        assert_eq!(DialogKind::FolderTrust.actions()[0].key, Key::Enter);
    }

    #[test]
    fn finds_the_first_run_screens() {
        let theme = " Let's get started.\n\n Choose the text style that looks best with your terminal\n To change this later, run /theme\n\n ❯ 1. Auto (match terminal)\n   2. Dark mode";
        assert_eq!(detect_dialog(theme), Some(DialogKind::Theme));
        let login = " Select login method:\n\n ❯ 1. Claude account with subscription\n   2. Anthropic Console account";
        assert_eq!(detect_dialog(login), Some(DialogKind::Login));
        assert!(
            DialogKind::Login.actions().is_empty(),
            "answered in a terminal"
        );
        let key = " Detected a custom API key in your environment\n Do you want to use this API key?\n ❯ 1. Yes\n   2. No (recommended)";
        assert_eq!(detect_dialog(key), Some(DialogKind::ApiKey));
        assert!(DialogKind::ApiKey.actions().is_empty());
    }

    #[test]
    fn finds_mcp_and_permission_prompts() {
        let one = "New MCP server found in this project: linear\n\n❯ 1. Use this MCP server\n  2. Use this and all future MCP servers in this project\n  3. Continue without using this MCP server";
        assert_eq!(detect_dialog(one), Some(DialogKind::McpServer));
        let many = "3 new MCP servers found in this project\nSelect any you wish to enable.";
        assert_eq!(detect_dialog(many), Some(DialogKind::McpServers));
        let bash = "│ Bash command\n│   npm test\n│ Do you want to proceed?\n│ ❯ 1. Yes\n│   2. Yes, and don't ask again for npm test commands\n│   3. No, and tell Claude what to do differently (esc)";
        assert_eq!(detect_dialog(bash), Some(DialogKind::Permission));
        let actions = DialogKind::Permission.actions();
        assert_eq!((actions[0].key, actions[1].key), (Key::Enter, Key::Escape));
        let bypass = "WARNING: Claude Code running in Bypass Permissions mode\n❯ 1. No, exit\n  2. Yes, I accept";
        assert_eq!(detect_dialog(bypass), Some(DialogKind::BypassPermissions));
    }

    #[test]
    fn press_enter_counts_only_at_the_bottom() {
        let bottom = "Your usage limit has reset\nPress enter to continue";
        assert_eq!(detect_dialog(bottom), Some(DialogKind::Continue));
        let mut quoted = String::from("● The script prints Press Enter to continue, then waits.\n");
        for i in 0..10 {
            quoted.push_str(&format!("line {i}\n"));
        }
        assert_eq!(
            detect_dialog(&quoted),
            None,
            "a quote higher up is not a dialog"
        );
    }

    #[test]
    fn an_ordinary_screen_is_no_dialog() {
        let repl =
            "╭────────────╮\n│ > Ajoute le scope studio │\n╰────────────╯\n  ? for shortcuts";
        assert_eq!(detect_dialog(repl), None);
        assert_eq!(detect_dialog(""), None);
        let mut long =
            String::from("Quick safety check: Is this a project you created or one you trust?\n");
        for i in 0..40 {
            long.push_str(&format!("● answer line {i}\n"));
        }
        assert_eq!(
            detect_dialog(&long),
            None,
            "scrolled far above: no longer shown"
        );
    }

    #[test]
    fn the_screen_draws_what_the_program_writes() {
        let mut screen = Screen::new();
        assert!(!screen.bracketed_paste());
        // Cursor moves and erases, as Claude Code's renderer sends them.
        assert!(!screen.feed(b"\x1b[?2004h\x1b[2J\x1b[1;1HBonjour\x1b[2;1Hligne"));
        assert!(screen.bracketed_paste());
        assert_eq!(screen.tail(5), vec!["Bonjour", "ligne"]);
        let trust = TRUST.replace('\n', "\r\n");
        assert!(screen.feed(trust.as_bytes()), "the dialog appeared");
        assert_eq!(
            screen.dialog().map(|d| d.kind),
            Some(DialogKind::FolderTrust)
        );
        assert!(!screen.feed(b""), "unchanged");
        assert!(screen.feed(b"\x1b[2J\x1b[1;1H> "), "the dialog went away");
        assert_eq!(screen.dialog(), None);
    }

    /// The trust prompt drawn on a clean screen, as the pty brings it.
    fn draw_trust(screen: &mut Screen, now: i64) -> bool {
        let trust = format!("\x1b[2J\x1b[1;1H{}", TRUST.replace('\n', "\r\n"));
        screen.feed_at(trust.as_bytes(), now)
    }

    fn clear(screen: &mut Screen, now: i64) -> bool {
        screen.feed_at(b"\x1b[2J\x1b[1;1H> ", now)
    }

    #[test]
    fn a_dialog_keeps_its_number_and_time_through_a_redraw() {
        let mut screen = Screen::new();
        assert!(draw_trust(&mut screen, 1_000));
        let first = screen.dialog().unwrap();
        assert_eq!((first.kind, first.since), (DialogKind::FolderTrust, 1_000));
        // Erased, then drawn again a moment later: the same dialog.
        assert!(clear(&mut screen, 1_200));
        assert!(draw_trust(&mut screen, 1_250));
        assert_eq!(screen.dialog(), Some(first));
        // Gone for longer than a redraw: a new one.
        assert!(clear(&mut screen, 2_000));
        assert!(draw_trust(&mut screen, 2_000 + REDRAW_GRACE_MS + 1));
        let second = screen.dialog().unwrap();
        assert_ne!(second.id, first.id);
        assert_eq!(second.since, 2_000 + REDRAW_GRACE_MS + 1);
    }

    #[test]
    fn an_answered_dialog_waits_no_more() {
        let mut screen = Screen::new();
        draw_trust(&mut screen, 1_000);
        let first = screen.dialog().unwrap();
        screen.mark_answered();
        assert_eq!(screen.dialog(), None, "its key is spent");
        assert_eq!(screen.shown(), Some(first), "still on the screen");
        // Claude Code draws a dialog again before any other screen: a new one, to answer anew.
        assert!(draw_trust(&mut screen, 1_100));
        let again = screen.dialog().unwrap();
        assert_ne!(again.id, first.id);
        assert_eq!(again.since, 1_100);
        // Answered, then gone and back at once: not the answered one either.
        screen.mark_answered();
        clear(&mut screen, 1_200);
        draw_trust(&mut screen, 1_250);
        assert_ne!(screen.dialog().unwrap().id, again.id);
        // A failed key: the dialog waits again.
        let shown = screen.dialog().unwrap();
        screen.mark_answered();
        screen.unmark_answered(shown.id);
        assert_eq!(screen.dialog(), Some(shown));
    }

    #[test]
    fn a_permission_prompt_shows_its_command() {
        let framed = "\
╭──────────────────────────────────────────────╮
│ Bash command                                 │
│                                              │
│   npm test -- --watch=false                  │
│   Run the tests once                         │
│                                              │
│ Do you want to proceed?                      │
│ ❯ 1. Yes                                     │
│   2. No, and tell Claude what to do (esc)    │
╰──────────────────────────────────────────────╯
";
        assert_eq!(
            prompt_lines(framed),
            [
                "Bash command",
                "  npm test -- --watch=false",
                "  Run the tests once"
            ]
        );
        let ruled = "● Je lance les tests.\n────────────────────\n Edit file\n src/main.rs\n Do you want to make this edit to main.rs?\n ❯ 1. Yes\n   2. No";
        assert_eq!(prompt_lines(ruled), ["Edit file", "src/main.rs"]);
        assert!(prompt_lines("> Bonjour\n  ? for shortcuts").is_empty());
        let mut screen = Screen::new();
        screen.feed_at(framed.replace('\n', "\r\n").as_bytes(), 1);
        assert_eq!(
            screen.dialog().map(|d| d.kind),
            Some(DialogKind::Permission)
        );
        assert_eq!(screen.prompt_lines().len(), 3);
    }
}
