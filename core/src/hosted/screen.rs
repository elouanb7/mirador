//! What a hosted session's terminal shows, read as a terminal would draw it (`vt100`), and the
//! blocking screens of Claude Code that no hook reports: the folder-trust prompt, the first-run
//! theme, the login, an MCP server to approve, a permission asked in the terminal…
//!
//! Detection reads the bottom of the screen in plain words (frames and the selection mark left
//! out). It is a heuristic on Claude Code's English texts (read in its 2.1.336 binary): a newer
//! version may word them otherwise, and then no dialog shows (the session waits; « Arrêter »
//! still works).

use std::num::NonZeroU16;

/// The terminal's size: wide enough that Claude Code's dialogs seldom wrap.
pub const ROWS: u16 = 40;
pub const COLS: u16 = 140;
/// Lines kept above the screen: the ring buffer of what scrolled away.
const SCROLLBACK: usize = 200;
/// Dialogs are looked for in the screen's last lines that hold something.
const DIALOG_LINES: usize = 30;
/// « Press Enter to continue » counts only at the very bottom.
const CONTINUE_LINES: usize = 6;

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

/// A button under a dialog: its words and the key it sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogAction {
    pub label: &'static str,
    pub key: Key,
}

/// The screens Claude Code blocks on, outside the hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
            Self::FolderTrust => "Claude Code demande s’il peut faire confiance à ce dossier",
            Self::Theme => "Claude Code demande un thème d’affichage",
            Self::Login => "Claude Code demande une connexion",
            Self::ApiKey => "Claude Code demande quelle clé API utiliser",
            Self::BypassPermissions => "Claude Code demande d’accepter le mode sans autorisations",
            Self::McpServers => "Le projet déclare plusieurs serveurs MCP",
            Self::McpServer => "Le projet déclare un serveur MCP",
            Self::Permission => "Claude Code demande une autorisation dans son terminal",
            Self::Continue => "Claude Code attend Entrée pour continuer",
        }
    }

    /// One or two sentences under the title.
    pub fn detail(self) -> &'static str {
        match self {
            Self::FolderTrust => {
                "Première session de Claude Code dans ce dossier : il demande si son contenu est sûr avant d’en lire les réglages. « Faire confiance au dossier » répond oui, comme dans un terminal ; sinon, arrêter la session."
            }
            Self::Theme => {
                "Premier lancement de Claude Code. Le thème ne compte pas ici : le terminal de la session n’est pas affiché."
            }
            Self::Login => {
                "La connexion se fait une fois dans un terminal, avec la commande claude ; la session se relance ensuite depuis Mirador."
            }
            Self::ApiKey => {
                "Une clé ANTHROPIC_API_KEY est définie dans l’environnement. Le choix se fait une fois dans un terminal, avec la commande claude dans ce dossier."
            }
            Self::BypassPermissions => {
                "Mirador n’accepte pas ce mode à la place de l’utilisateur : le choix se fait dans un terminal, ou en retirant ce mode des réglages de Claude Code."
            }
            Self::McpServers => {
                "Le choix des serveurs du fichier .mcp.json se fait une fois dans un terminal, avec la commande claude dans ce dossier."
            }
            Self::McpServer => {
                "Claude Code demande s’il peut utiliser le serveur du fichier .mcp.json de ce projet. « Utiliser le serveur » l’accepte pour ce projet ; sinon, arrêter la session."
            }
            Self::Permission => {
                "La demande n’est pas passée par Mirador (hooks absents, ou attente dépassée). « Autoriser » accepte cette fois seulement ; « Refuser » répond non."
            }
            Self::Continue => {
                "Un message de Claude Code demande d’appuyer sur Entrée, après la reprise d’une limite d’usage par exemple."
            }
        }
    }

    /// The buttons that answer it, the first one the main one. None: the user answers it
    /// elsewhere (a terminal), or stops the session.
    pub fn actions(self) -> &'static [DialogAction] {
        const TRUST: &[DialogAction] = &[DialogAction {
            label: "Faire confiance au dossier",
            key: Key::Enter,
        }];
        const THEME: &[DialogAction] = &[DialogAction {
            label: "Garder le thème proposé",
            key: Key::Enter,
        }];
        const MCP: &[DialogAction] = &[DialogAction {
            label: "Utiliser le serveur",
            key: Key::Enter,
        }];
        const PERMISSION: &[DialogAction] = &[
            DialogAction {
                label: "Autoriser",
                key: Key::Enter,
            },
            DialogAction {
                label: "Refuser",
                key: Key::Escape,
            },
        ];
        const CONTINUE: &[DialogAction] = &[DialogAction {
            label: "Continuer",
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

/// The terminal of one hosted session: every byte Claude Code writes goes through it.
pub struct Screen {
    parser: vt100::Parser,
    dialog: Option<DialogKind>,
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
        }
    }

    /// Takes what the program wrote. True when the dialog shown changed.
    pub fn feed(&mut self, bytes: &[u8]) -> bool {
        self.parser.process(bytes);
        let dialog = detect_dialog(&self.text());
        let changed = dialog != self.dialog;
        self.dialog = dialog;
        changed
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

    pub fn dialog(&self) -> Option<DialogKind> {
        self.dialog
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
        assert_eq!(screen.dialog(), Some(DialogKind::FolderTrust));
        assert!(!screen.feed(b""), "unchanged");
        assert!(screen.feed(b"\x1b[2J\x1b[1;1H> "), "the dialog went away");
        assert_eq!(screen.dialog(), None);
    }
}
