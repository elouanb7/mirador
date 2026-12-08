//! What Mirador writes into a hosted session's terminal, always after the user's ↩ or click:
//! the message as a terminal pastes it, then Enter; Échap to interrupt; the key a dialog's
//! button stands for. Never anything on its own.

use super::HostedError;

/// The Enter key, as a terminal sends it (a carriage return).
pub const ENTER: &[u8] = b"\r";
/// The Escape key: interrupts Claude while it works, as Échap in the terminal.
pub const ESCAPE: &[u8] = b"\x1b";
/// Bracketed paste: what a terminal puts around a pasted text once the program asked for it
/// (`ESC [ ? 2004 h`), so line breaks inside do not send the message.
pub const PASTE_START: &[u8] = b"\x1b[200~";
pub const PASTE_END: &[u8] = b"\x1b[201~";

/// The bytes that put `text` in Claude Code's input box, without sending it: Enter goes
/// apart, a moment later, once the paste is taken. `text` was checked before (no control
/// character but line breaks and tabs: `follow_up::validate_with`).
///
/// With bracketed paste on, the text is pasted whole, its line breaks written as a terminal
/// writes them (`\r`). Without it (a program that never asked), only one line without tab can
/// be typed: a line break would send it early, a tab would complete instead.
pub fn message_bytes(text: &str, bracketed_paste: bool) -> Result<Vec<u8>, HostedError> {
    if bracketed_paste {
        let body = text.replace("\r\n", "\n").replace('\n', "\r");
        let mut bytes = Vec::with_capacity(body.len() + PASTE_START.len() + PASTE_END.len());
        bytes.extend_from_slice(PASTE_START);
        bytes.extend_from_slice(body.as_bytes());
        bytes.extend_from_slice(PASTE_END);
        return Ok(bytes);
    }
    if text.contains(['\n', '\r', '\t']) {
        return Err(HostedError::NeedsPaste);
    }
    Ok(text.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pastes_the_message_whole() {
        assert_eq!(
            message_bytes("Lance les tests", true).unwrap(),
            b"\x1b[200~Lance les tests\x1b[201~".to_vec()
        );
        assert_eq!(
            message_bytes("ligne 1\nligne 2\r\nligne 3\tfin", true).unwrap(),
            b"\x1b[200~ligne 1\rligne 2\rligne 3\tfin\x1b[201~".to_vec()
        );
        assert_eq!(
            message_bytes("é ✓", true).unwrap()[6..],
            *"é ✓\x1b[201~".as_bytes()
        );
    }

    #[test]
    fn without_paste_only_one_line_is_typed() {
        assert_eq!(
            message_bytes("/compact", false).unwrap(),
            b"/compact".to_vec()
        );
        assert!(matches!(
            message_bytes("ligne 1\nligne 2", false),
            Err(HostedError::NeedsPaste)
        ));
        assert!(matches!(
            message_bytes("a\tb", false),
            Err(HostedError::NeedsPaste)
        ));
    }
}
