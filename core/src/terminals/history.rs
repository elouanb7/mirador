//! What a terminal wrote, kept for whoever shows it: the last [`MAX_BYTES`], each byte at its
//! place since the start. A view asks for what came after the last byte it drew, so that it
//! opens on the past, never loses its place, and never holds the program up.

use std::collections::VecDeque;

/// A few thousand lines; what was before is gone.
pub const MAX_BYTES: usize = 512 * 1024;

#[derive(Debug, Default)]
pub struct History {
    bytes: VecDeque<u8>,
    /// The place of the first byte kept.
    start: u64,
}

/// What a view has to draw next.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Output {
    pub bytes: Vec<u8>,
    /// Where to ask from next time.
    pub next: u64,
    /// Bytes the view had not drawn are gone: what follows does not join what it shows.
    pub skipped: bool,
}

impl History {
    pub fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend(bytes);
        let over = self.bytes.len().saturating_sub(MAX_BYTES);
        if over == 0 {
            return;
        }
        // From a new line on: never from the middle of a color or of a letter.
        let cut = self
            .bytes
            .iter()
            .skip(over)
            .position(|b| *b == b'\n')
            .map_or(over, |at| over + at + 1);
        self.bytes.drain(..cut);
        self.start += cut as u64;
    }

    /// What follows does not come after what is kept (the line to the terminal was cut and it
    /// tells everything again): a view starts over.
    pub fn restart(&mut self) {
        self.start = self.end() + 1;
        self.bytes.clear();
    }

    /// The place after the last byte.
    pub fn end(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }

    /// Everything from `from` on; the whole of what is kept for a new view (`None`).
    pub fn read(&self, from: Option<u64>) -> Output {
        let wanted = from.unwrap_or(self.start);
        // A place of another life of the terminal: from the start.
        let at = if wanted > self.end() {
            self.start
        } else {
            wanted.max(self.start)
        };
        let offset = usize::try_from(at - self.start).unwrap_or(0);
        Output {
            bytes: self.bytes.iter().skip(offset).copied().collect(),
            next: self.end(),
            skipped: wanted < self.start,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_reads_from_where_it_was() {
        let mut history = History::default();
        history.push(b"one\r\n");
        let first = history.read(None);
        assert_eq!(first.bytes, b"one\r\n");
        assert!(!first.skipped);
        history.push(b"two");
        assert_eq!(history.read(Some(first.next)).bytes, b"two");
        assert!(history.read(Some(history.end())).bytes.is_empty());
        // Another view sees everything.
        assert_eq!(history.read(None).bytes, b"one\r\ntwo");
        assert_eq!(history.read(Some(99)).bytes, b"one\r\ntwo");
    }

    #[test]
    fn a_view_starts_over_when_everything_is_told_again() {
        let mut history = History::default();
        history.push(b"one two");
        let drawn = history.read(None).next;
        history.restart();
        history.push(b"one two three");
        let output = history.read(Some(drawn));
        assert!(output.skipped);
        assert_eq!(output.bytes, b"one two three");
    }

    #[test]
    fn the_oldest_lines_go_first() {
        let mut history = History::default();
        let line = format!("{}\n", "a".repeat(99));
        for _ in 0..(MAX_BYTES / 100 + 50) {
            history.push(line.as_bytes());
        }
        let output = history.read(Some(0));
        assert!(output.skipped);
        assert!(output.bytes.len() <= MAX_BYTES);
        // From the start of a line.
        assert!(output.bytes.starts_with(line.as_bytes()));
        assert_eq!(output.next, 100 * (MAX_BYTES as u64 / 100 + 50));
    }
}
