//! What Mirador writes into a hosted session's terminal, always after the user's ↩ or click:
//! the message as typed there, then Enter; Échap to interrupt; the key a dialog's
//! button stands for. Never anything on its own.

use super::HostedError;

/// The Enter key, as a terminal sends it (a carriage return).
pub const ENTER: &[u8] = b"\r";
/// The Escape key: interrupts Claude while it works, as Échap in the terminal.
pub const ESCAPE: &[u8] = b"\x1b";
/// Bracketed paste: what a terminal puts around a pasted text once the program asked for it
/// (`ESC [ ? 2004 h`), so that nothing in it acts as a key.
pub const PASTE_START: &[u8] = b"\x1b[200~";
pub const PASTE_END: &[u8] = b"\x1b[201~";

/// Characters of a typed line in one go. Claude Code takes a longer paste (about 800 characters, or
/// 4 lines) for a text that comes from elsewhere, and tells its model so.
const TYPED_AT_ONCE: usize = 400;
/// The line break of its input box, typed (Ctrl+J): `\r` would send the message.
const LINE_BREAK: u8 = b'\n';

/// The bytes that put `text` in Claude Code's input box, without sending it: Enter goes
/// apart, a moment later, once the text is taken. `text` was checked before (no control
/// character but line breaks and tabs: `follow_up::validate_with`).
///
/// With bracketed paste on, what the user wrote in Mirador goes in as typed, line by line: these are
/// their words, and Claude reads them so. What they pasted there (`pasted`) goes in as one paste, as
/// it would in a terminal: Claude Code marks a long one, for its model to know it from the user's
/// own words. Without bracketed paste (a program that never asked for it), only one line without tab
/// can be typed: a line break would send it early, a tab would complete instead.
pub fn message_bytes(
    text: &str,
    pasted: &[String],
    bracketed_paste: bool,
) -> Result<Vec<u8>, HostedError> {
    if !bracketed_paste {
        if text.contains(['\n', '\r', '\t']) {
            return Err(HostedError::NeedsPaste);
        }
        return Ok(text.as_bytes().to_vec());
    }
    let text = text.replace("\r\n", "\n");
    let mut bytes = Vec::with_capacity(text.len() * 2);
    for piece in pieces(&text, pasted) {
        match piece {
            Piece::Pasted(block) => push_paste(&mut bytes, &block.replace('\n', "\r")),
            Piece::Typed(words) => {
                for (rank, line) in words.split('\n').enumerate() {
                    if rank > 0 {
                        bytes.push(LINE_BREAK);
                    }
                    push_line(&mut bytes, line);
                }
            }
        }
    }
    // A list of files opens under a mention, and would take the Enter: a space closes it.
    if ends_with_mention(&text) {
        push_paste(&mut bytes, " ");
    }
    Ok(bytes)
}

fn push_paste(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend_from_slice(PASTE_START);
    bytes.extend_from_slice(text.as_bytes());
    bytes.extend_from_slice(PASTE_END);
}

/// A line, in as many goes as it takes, cut after a space when there is one.
fn push_line(bytes: &mut Vec<u8>, line: &str) {
    let mut rest = line;
    while let Some((cut, _)) = rest.char_indices().nth(TYPED_AT_ONCE) {
        let cut = rest[..cut].rfind(' ').map_or(cut, |space| space + 1);
        push_paste(bytes, &rest[..cut]);
        rest = &rest[cut..];
    }
    if !rest.is_empty() {
        push_paste(bytes, rest);
    }
}

/// The message ends in a mention: `… @src/a.ts`, `… @"mes notes.md"`.
fn ends_with_mention(text: &str) -> bool {
    let starts_word = |at: usize| {
        text[..at]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace)
    };
    match text.strip_suffix('"') {
        Some(quoted) => quoted.rfind("@\"").is_some_and(starts_word),
        None => text
            .rsplit(char::is_whitespace)
            .next()
            .is_some_and(|word| word.starts_with('@')),
    }
}

/// A part of the message, as the user made it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece<'a> {
    Typed(&'a str),
    Pasted(&'a str),
}

/// The message cut in what the user typed and what they pasted in Mirador's field. A block changed
/// since it was pasted counts for the lines left as they were.
fn pieces<'a>(text: &'a str, pasted: &[String]) -> Vec<Piece<'a>> {
    let blocks: Vec<String> = pasted
        .iter()
        .map(|block| block.replace("\r\n", "\n").replace('\r', "\n"))
        .collect();
    let mut blocks: Vec<&str> = blocks
        .iter()
        .map(|block| block.trim())
        .filter(|block| block.contains('\n') || block.chars().count() > TYPED_AT_ONCE)
        .collect();
    // A block inside another one is only a part of it.
    blocks.sort_by_key(|block| std::cmp::Reverse(block.len()));
    let mut pieces = vec![Piece::Typed(text)];
    for block in blocks {
        let found = split_typed(&pieces, |words| whole(words, block));
        pieces = if found == pieces {
            split_typed(&pieces, |words| kept_lines(words, block))
        } else {
            found
        };
    }
    pieces.retain(|piece| !matches!(piece, Piece::Typed("")));
    pieces
}

/// Every typed piece, cut at the ranges `find` gives (in order, apart from each other).
fn split_typed<'a>(
    pieces: &[Piece<'a>],
    find: impl Fn(&str) -> Vec<std::ops::Range<usize>>,
) -> Vec<Piece<'a>> {
    let mut cut = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let Piece::Typed(words) = *piece else {
            cut.push(*piece);
            continue;
        };
        let mut from = 0;
        for range in find(words) {
            if range.start > from {
                cut.push(Piece::Typed(&words[from..range.start]));
            }
            cut.push(Piece::Pasted(&words[range.clone()]));
            from = range.end;
        }
        if from < words.len() {
            cut.push(Piece::Typed(&words[from..]));
        }
    }
    cut
}

fn whole(words: &str, block: &str) -> Vec<std::ops::Range<usize>> {
    words
        .match_indices(block)
        .map(|(at, found)| at..at + found.len())
        .collect()
}

/// The runs of at least two lines of `block`, empty ones in between.
fn kept_lines(words: &str, block: &str) -> Vec<std::ops::Range<usize>> {
    let known: std::collections::HashSet<&str> = block
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let mut runs = Vec::new();
    // The run going on: where it starts and ends, and its lines.
    let mut run: Option<(std::ops::Range<usize>, usize)> = None;
    let mut at = 0;
    for line in words.split('\n') {
        let (start, end) = (at, at + line.len());
        at = end + 1;
        if line.trim().is_empty() {
            continue;
        }
        if known.contains(line.trim()) {
            run = Some(match run {
                Some((range, lines)) => (range.start..end, lines + 1),
                None => (start..end, 1),
            });
        } else {
            runs.extend(run.take());
        }
    }
    runs.extend(run);
    runs.into_iter()
        .filter(|(_, lines)| *lines > 1)
        .map(|(range, _)| range)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str, pasted: &[&str]) -> String {
        let pasted: Vec<String> = pasted.iter().map(ToString::to_string).collect();
        let bytes = message_bytes(text, &pasted, true).unwrap();
        // « and » around each paste, to read them.
        String::from_utf8(bytes)
            .unwrap()
            .replace("\x1b[200~", "«")
            .replace("\x1b[201~", "»")
    }

    #[test]
    fn the_users_words_go_in_line_by_line() {
        assert_eq!(typed("Lance les tests", &[]), "«Lance les tests»");
        assert_eq!(
            typed("ligne 1\nligne 2\r\n\n  - é ✓\tfin", &[]),
            "«ligne 1»\n«ligne 2»\n\n«  - é ✓\tfin»"
        );
    }

    #[test]
    fn a_long_line_goes_in_several_goes() {
        let line = "mot ".repeat(300) + "fin";
        let bytes = typed(&line, &[]);
        assert_eq!(bytes.replace(['«', '»'], ""), line);
        let goes: Vec<&str> = bytes.split_terminator('»').collect();
        assert_eq!(goes.len(), 4);
        assert!(
            goes.iter()
                .all(|go| go.chars().count() <= TYPED_AT_ONCE + 1)
        );
        assert!(goes[..3].iter().all(|go| go.ends_with("mot ")));
        // Without a space to cut after, wherever it comes, never inside a character.
        let line = "é".repeat(900);
        assert_eq!(typed(&line, &[]).replace(['«', '»'], ""), line);
    }

    #[test]
    fn a_pasted_block_stays_one_paste() {
        let log = "erreur A\n\n  erreur B\nerreur C";
        assert_eq!(
            typed(
                &format!("Regarde :\n{log}\nCorrige."),
                &[&format!("{log}\n")]
            ),
            "«Regarde :»\n«erreur A\r\r  erreur B\rerreur C»\n«Corrige.»"
        );
        // On the line of the words around it, and twice.
        assert_eq!(typed("a x\ny b x\ny", &["x\r\ny"]), "«a »«x\ry»« b »«x\ry»");
        // Two blocks, one inside the other.
        assert_eq!(typed("1\n2\n3", &["1\n2", "1\n2\n3"]), "«1\r2\r3»");
        // A word pasted is a word.
        assert_eq!(typed("un mot", &["mot"]), "«un mot»");
        assert_eq!(typed("rien", &["x\ny", ""]), "«rien»");
    }

    #[test]
    fn a_block_changed_since_keeps_its_other_lines_as_pasted() {
        assert_eq!(
            typed("Vois :\n1\n2\nchangé\n4\n\n5\nmerci", &["1\n2\n3\n4\n\n5"]),
            "«Vois :»\n«1\r2»\n«changé»\n«4\r\r5»\n«merci»"
        );
    }

    #[test]
    fn a_space_after_a_mention_at_the_end() {
        assert_eq!(typed("vois @src/a.ts", &[]), "«vois @src/a.ts»« »");
        assert_eq!(typed("@\"mes notes.md\"", &[]), "«@\"mes notes.md\"»« »");
        assert_eq!(typed("vois @a.ts vite", &[]), "«vois @a.ts vite»");
        assert_eq!(typed("à moi@exemple.fr", &[]), "«à moi@exemple.fr»");
        assert_eq!(typed("il dit \"oui\"", &[]), "«il dit \"oui\"»");
    }

    #[test]
    fn without_paste_only_one_line_is_typed() {
        assert_eq!(
            message_bytes("/compact", &[], false).unwrap(),
            b"/compact".to_vec()
        );
        assert!(matches!(
            message_bytes("ligne 1\nligne 2", &[], false),
            Err(HostedError::NeedsPaste)
        ));
        assert!(matches!(
            message_bytes("a\tb", &[], false),
            Err(HostedError::NeedsPaste)
        ));
    }
}
