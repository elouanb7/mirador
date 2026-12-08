//! The overview's order of its workspaces, as Swift sees it. The work is in
//! `mirador_core::present::overview_order`.

use mirador_core::present;

/// What orders a workspace in the overview, besides the core's own order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct OverviewOrderItem {
    /// A session of it waits for the user.
    pub waits: bool,
    /// A session of it runs.
    pub runs: bool,
    /// An editor window shows it (the app sees the windows, the core does not).
    pub open: bool,
}

/// The overview's order of workspaces given in the core's order: what waits, then what runs,
/// then what has a window open, then the rest. Returns their indices.
#[uniffi::export]
pub fn overview_order(items: Vec<OverviewOrderItem>) -> Vec<u32> {
    let flags: Vec<(bool, bool, bool)> = items.iter().map(|i| (i.waits, i.runs, i.open)).collect();
    present::overview_order(&flags)
        .into_iter()
        .map(|i| i as u32)
        .collect()
}

/// « Aucune demande », « 1 demande », « 2 demandes »: the notch's count when it leaves out the
/// requests of the conversation open in the chat.
#[uniffi::export]
pub fn pending_count_label(count: u32) -> String {
    present::pending_count(count as usize)
}
