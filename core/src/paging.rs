//! Pages of a long list (« Vue d'ensemble » with forty workspaces): which items a page shows, and
//! its words, « 1–10 sur 43 ». Shared by every interface, so they page the same way.

/// One page of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slice {
    /// The page shown, from 0; brought back to the last one when the list shrank.
    pub page: u32,
    /// How many pages, 1 at least.
    pub pages: u32,
    /// The items shown: `start..end`.
    pub start: u32,
    pub end: u32,
    /// « 1–10 sur 43 », « 43 sur 43 »; empty for an empty list.
    pub label: String,
}

impl Slice {
    pub fn has_previous(&self) -> bool {
        self.page > 0
    }

    pub fn has_next(&self) -> bool {
        self.page + 1 < self.pages
    }
}

/// Page `page` of a list of `total` items, `size` a page.
pub fn slice(total: u32, size: u32, page: u32) -> Slice {
    let size = size.max(1);
    let pages = total.div_ceil(size).max(1);
    let page = page.min(pages - 1);
    let start = page.saturating_mul(size).min(total);
    let end = start.saturating_add(size).min(total);
    let label = match total {
        0 => String::new(),
        _ if end - start == 1 => tr!("{0} sur {1}", end, total),
        _ => tr!("{0}–{1} sur {2}", start + 1, end, total),
    };
    Slice {
        page,
        pages,
        start,
        end,
        label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_a_list_and_keeps_in_range() {
        let first = slice(43, 10, 0);
        assert_eq!((first.start, first.end, first.pages), (0, 10, 5));
        assert_eq!(first.label, "1–10 sur 43");
        assert!(!first.has_previous() && first.has_next());
        let last = slice(43, 10, 4);
        assert_eq!((last.start, last.end), (40, 43));
        assert_eq!(last.label, "41–43 sur 43");
        assert!(last.has_previous() && !last.has_next());
        // The list shrank under the page shown: its last page.
        let shrunk = slice(12, 10, 4);
        assert_eq!((shrunk.page, shrunk.start, shrunk.end), (1, 10, 12));
        assert_eq!(slice(41, 10, 9).label, "41 sur 41");
        let one = slice(7, 10, 0);
        assert_eq!((one.pages, one.end), (1, 7));
        assert!(!one.has_next());
        let empty = slice(0, 10, 3);
        assert_eq!(
            (empty.page, empty.pages, empty.start, empty.end),
            (0, 1, 0, 0)
        );
        assert_eq!(empty.label, "");
        assert_eq!(slice(5, 0, 2).pages, 5, "a page holds one item at least");
    }
}
