//! Pages of a long list, as Swift sees them. The work is in `mirador_core::paging`.

use mirador_core::paging;

/// One page of a list: the items it shows (`start..end`) and its words.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PageSlice {
    /// The page shown, from 0; brought back to the last one when the list shrank.
    pub page: u32,
    /// How many pages, 1 at least: no control is needed below 2.
    pub pages: u32,
    pub start: u32,
    pub end: u32,
    /// « 1–10 sur 43 ».
    pub label: String,
    pub has_previous: bool,
    pub has_next: bool,
}

/// Page `page` (from 0) of a list of `total` items, `page_size` a page.
#[uniffi::export]
pub fn page_slice(total: u32, page_size: u32, page: u32) -> PageSlice {
    let slice = paging::slice(total, page_size, page);
    PageSlice {
        has_previous: slice.has_previous(),
        has_next: slice.has_next(),
        page: slice.page,
        pages: slice.pages,
        start: slice.start,
        end: slice.end,
        label: slice.label,
    }
}
