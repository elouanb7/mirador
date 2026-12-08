//! Where a dictated text goes in the composer's draft: in place of the selection the field had
//! when the recording started, with a space on either side when it would touch the words
//! around it; and « Relecture par Haiku » putting its correction in its place, as long as the
//! user has not changed it meanwhile. Offsets are UTF-16 units, as the interfaces' fields count
//! them (NSString, JavaScript); nothing here is ever sent.

/// Characters a dictated text sticks to: no space before them.
const CLOSING: [char; 11] = [',', '.', ';', ':', '!', '?', ')', ']', '}', '…', '»'];

/// The spaces to add before and after `text` so that it does not touch `before` and `after`,
/// the characters around the place it goes (`None` at an end of the draft).
pub fn spaces(
    text: &str,
    before: Option<char>,
    after: Option<char>,
) -> (&'static str, &'static str) {
    let (Some(first), Some(last)) = (text.chars().next(), text.chars().last()) else {
        return ("", "");
    };
    let lead = before
        .is_some_and(|c| !c.is_whitespace() && c != '(' && c != '«' && !CLOSING.contains(&first));
    let trail =
        after.is_some_and(|c| !c.is_whitespace() && !CLOSING.contains(&c) && !last.is_whitespace());
    (if lead { " " } else { "" }, if trail { " " } else { "" })
}

/// A draft with a dictated text in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spliced {
    pub draft: String,
    /// Where the text went, spaces added around it included (UTF-16): what [`replace`] checks
    /// before putting the reviewed text in its place. The caret goes to `end`.
    pub start: usize,
    pub end: usize,
}

/// `text` in place of the UTF-16 range `start..end` of `draft` (the selection; an empty one is
/// the caret), spaced from the words around it. A range outside the draft, or inside a
/// character, is moved to the nearest place a caret stands.
pub fn insert(draft: &str, start: usize, end: usize, text: &str) -> Spliced {
    let start_byte = byte_at(draft, start);
    let end_byte = byte_at(draft, end).max(start_byte);
    let head = &draft[..start_byte];
    let tail = &draft[end_byte..];
    let (lead, trail) = spaces(text, head.chars().last(), tail.chars().next());
    let written = format!("{lead}{text}{trail}");
    let start = utf16_len(head);
    Spliced {
        draft: format!("{head}{written}{tail}"),
        start,
        end: start + utf16_len(&written),
    }
}

/// `text` at the end of `draft`: where the dictation goes when the field it started in is gone
/// (the chat closed, another conversation shown meanwhile).
pub fn appended(text: &str, draft: &str) -> String {
    let (lead, _) = spaces(text, draft.chars().last(), None);
    format!("{draft}{lead}{text}")
}

/// The reviewed `text` in place of the dictated one, at `start..end`, if the draft still has
/// `expected` there (the user did not change it meanwhile); `None` otherwise.
pub fn replace(
    draft: &str,
    start: usize,
    end: usize,
    expected: &str,
    text: &str,
) -> Option<Spliced> {
    let start_byte = exact_byte_at(draft, start)?;
    let end_byte = exact_byte_at(draft, end)?;
    if start_byte > end_byte || &draft[start_byte..end_byte] != expected {
        return None;
    }
    Some(insert(draft, start, end, text))
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The byte where UTF-16 offset `offset` stands, if a character starts there (or the end).
fn exact_byte_at(text: &str, offset: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, c) in text.char_indices() {
        if units == offset {
            return Some(byte);
        }
        if units > offset {
            return None;
        }
        units += c.len_utf16();
    }
    (units == offset).then_some(text.len())
}

/// The byte where UTF-16 offset `offset` stands, moved back to a character's start inside a
/// surrogate pair, and to the end past it.
fn byte_at(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (byte, c) in text.char_indices() {
        let next = units + c.len_utf16();
        if next > offset {
            return byte;
        }
        units = next;
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaces_keep_words_apart_and_punctuation_close() {
        assert_eq!(spaces("lance", Some('x'), Some('y')), (" ", " "));
        assert_eq!(spaces("lance", Some(' '), Some('\n')), ("", ""));
        assert_eq!(spaces("lance", None, None), ("", ""));
        assert_eq!(spaces(", puis relis", Some('s'), None), ("", ""));
        assert_eq!(spaces("lance", Some('('), Some(')')), ("", ""));
        assert_eq!(spaces("lance", Some('«'), Some('»')), ("", ""));
        assert_eq!(spaces("", Some('a'), Some('b')), ("", ""));
    }

    #[test]
    fn the_text_goes_at_the_caret() {
        let spliced = insert("Corrige le bug", 7, 7, "vite");
        assert_eq!(spliced.draft, "Corrige vite le bug");
        assert_eq!((spliced.start, spliced.end), (7, 12));
        let at_end = insert("Corrige le bug", 14, 14, "du cœur.");
        assert_eq!(at_end.draft, "Corrige le bug du cœur.");
        assert_eq!(at_end.end, 23);
        let empty = insert("", 0, 0, "Bonjour");
        assert_eq!(empty.draft, "Bonjour");
        assert_eq!((empty.start, empty.end), (0, 7));
    }

    #[test]
    fn the_selection_is_replaced() {
        let spliced = insert("Corrige le bug", 8, 10, "ce");
        assert_eq!(spliced.draft, "Corrige ce bug");
        assert_eq!((spliced.start, spliced.end), (8, 10));
    }

    #[test]
    fn offsets_count_utf16_units() {
        // « 🙂 » is two UTF-16 units.
        let spliced = insert("🙂ok", 2, 2, "très");
        assert_eq!(spliced.draft, "🙂 très ok");
        assert_eq!((spliced.start, spliced.end), (2, 8));
        // Inside the pair: before it.
        assert_eq!(insert("🙂", 1, 1, "a").draft, "a 🙂");
        // Past the end: at the end.
        assert_eq!(insert("ok", 9, 12, "là").draft, "ok là");
    }

    #[test]
    fn appended_when_the_field_is_gone() {
        assert_eq!(appended("relis", "Corrige"), "Corrige relis");
        assert_eq!(appended("relis", "Corrige "), "Corrige relis");
        assert_eq!(appended("relis", ""), "relis");
    }

    #[test]
    fn the_review_replaces_an_unchanged_dictation_only() {
        let dictated = insert("Note :", 6, 6, "la fonction par setting");
        assert_eq!(dictated.draft, "Note : la fonction par setting");
        let written = " la fonction par setting";
        let reviewed = replace(
            &dictated.draft,
            dictated.start,
            dictated.end,
            written,
            "la fonction parse_settings",
        )
        .unwrap();
        assert_eq!(reviewed.draft, "Note : la fonction parse_settings");
        assert_eq!(reviewed.end, utf16_len(&reviewed.draft));
        // Changed meanwhile, or offsets that no longer fit: left alone.
        assert_eq!(replace("Note : autre chose", 6, 30, written, "x"), None);
        assert_eq!(replace("🙂", 1, 2, "", "x"), None);
    }
}
