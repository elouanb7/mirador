//! The sessions Mirador started itself, kept across runs: once stopped (Mirador quit, or
//! « Arrêter »), the chat still tells they were Mirador's and offers « Reprendre dans Cursor »
//! rather than « Session lancée dans un terminal ».

use crate::store::{Store, StoreError};
use std::collections::BTreeSet;

/// The `settings` key: a JSON list of session ids, the latest last.
pub const HISTORY_KEY: &str = "hosted_sessions";
/// The oldest ones go past this many.
const MAX_KEPT: usize = 200;

/// Every session Mirador hosted that is still remembered.
pub fn list(store: &Store) -> Result<BTreeSet<String>, StoreError> {
    Ok(read(store)?.into_iter().collect())
}

/// Remembers a session Mirador starts.
pub fn remember(store: &Store, session_id: &str) -> Result<(), StoreError> {
    let mut ids = read(store)?;
    ids.retain(|id| id != session_id);
    ids.push(session_id.to_string());
    let excess = ids.len().saturating_sub(MAX_KEPT);
    ids.drain(..excess);
    store.set_setting(
        HISTORY_KEY,
        &serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()),
    )
}

fn read(store: &Store) -> Result<Vec<String>, StoreError> {
    Ok(store
        .setting(HISTORY_KEY)?
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_sessions() {
        let store = Store::open_in_memory().unwrap();
        assert!(list(&store).unwrap().is_empty());
        remember(&store, "a").unwrap();
        remember(&store, "b").unwrap();
        remember(&store, "a").unwrap();
        assert_eq!(read(&store).unwrap(), ["b", "a"]);
        for i in 0..MAX_KEPT {
            remember(&store, &format!("s{i}")).unwrap();
        }
        let ids = list(&store).unwrap();
        assert_eq!(ids.len(), MAX_KEPT);
        assert!(!ids.contains("b") && ids.contains("s0"));
    }
}
